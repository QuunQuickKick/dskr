use std::collections::HashMap;
use std::ffi::OsStr;
use std::ops::{Index, IndexMut};

/// ファイル識別子の取得源。
///
/// 64 ビット値と 128 ビット値は同じ数値でも別物として扱うため、
/// [`FileId`] の同一性比較にも取得源を含めます。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdentitySource {
    /// Unix の `(device, inode)`。
    UnixDevIno,
    /// Windows の `BY_HANDLE_FILE_INFORMATION` の 64 ビット file index。
    WindowsFileIndex64,
    /// Windows の `FILE_ID_INFO` の 128 ビット FileId。
    WindowsFileId128,
    /// 取得源を特定できない。
    Unknown,
}

impl IdentitySource {
    /// 現在のプラットフォームで優先する取得源。
    pub const fn preferred() -> Self {
        #[cfg(unix)]
        let source = Self::UnixDevIno;
        #[cfg(windows)]
        let source = Self::WindowsFileId128;
        #[cfg(not(any(unix, windows)))]
        let source = Self::Unknown;
        source
    }
}

/// 走査時と削除時の同一性を確認するためのファイル識別子。
///
/// Unix では `(device, inode)`、Windows では `(volume serial, file index)` を
/// 保持します。Windows の 128 ビット FileId (`FILE_ID_INFO`) は `index` の
/// 下位 128 ビットに格納し、取得源を `source` に記録します。値が取得できない
/// 場合は [`FileId::UNKNOWN`] を使い、削除時は安全側に倒して拒否します。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    pub volume: u64,
    pub index: u128,
    pub source: IdentitySource,
}

impl FileId {
    /// 識別情報を取得できなかったことを表す。
    pub const UNKNOWN: FileId = FileId {
        volume: 0,
        index: 0,
        source: IdentitySource::Unknown,
    };

    /// 取得源を指定してファイル識別子を作る。
    pub const fn new(volume: u64, index: u128, source: IdentitySource) -> Self {
        Self {
            volume,
            index,
            source,
        }
    }

    /// Unix の `(device, inode)` から作る。
    pub const fn unix(device: u64, inode: u64) -> Self {
        Self::new(device, inode as u128, IdentitySource::UnixDevIno)
    }

    /// Windows の 64 ビット file index から作る。
    pub const fn windows_index_64(volume: u64, index: u64) -> Self {
        Self::new(volume, index as u128, IdentitySource::WindowsFileIndex64)
    }

    /// Windows の 128 ビット FileId から作る。
    pub const fn windows_id_128(volume: u64, identifier: [u8; 16]) -> Self {
        Self::new(
            volume,
            u128::from_le_bytes(identifier),
            IdentitySource::WindowsFileId128,
        )
    }

    /// 有効な識別情報か。0 または取得源不明は無効値として扱う。
    pub fn is_known(self) -> bool {
        self.volume != 0 && self.index != 0 && self.source != IdentitySource::Unknown
    }
}

/// ノード種別。Other はシンボリックリンク・ジャンクション・特殊ファイルなど。
/// Blocked は -x / --local-only などにより走査しないと決めた実ディレクトリ
/// (中身は集計されない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Dir,
    File,
    Other,
    Blocked,
}

/// ファイル名を格納するアリーナのチャンクサイズ。
const NAME_CHUNK_BYTES: usize = 1 << 20;
/// チャンク数の上限。1 MiB × 65,535 = 64 GiB。
const MAX_NAME_CHUNKS: usize = u16::MAX as usize;

/// アリーナ内のファイル名への参照。
#[derive(Clone, Copy, Debug)]
struct NameRef {
    /// チャンク内のバイト位置。
    offset: u32,
    /// バイト長。
    len: u32,
    /// チャンク番号。
    chunk: u16,
}

impl NameRef {
    /// 空の名前。`NameArena::new` がチャンク 0 を必ず作るため有効。
    const EMPTY: NameRef = NameRef {
        offset: 0,
        len: 0,
        chunk: 0,
    };
}

/// ファイル名を連続領域に格納するアリーナ。
///
/// `OsStr` のエンコード済みバイト列をそのまま保持する (UTF-8 への変換はしない)。
/// 1 MiB のチャンクを必要に応じて追加し、合計が上限を超えた場合だけ `None` を
/// 返す。呼び出し側は走査を打ち切り、親に `truncated` を立てる。
struct NameArena {
    chunks: Vec<Vec<u8>>,
}

impl NameArena {
    fn new() -> NameArena {
        NameArena {
            chunks: vec![Vec::with_capacity(NAME_CHUNK_BYTES)],
        }
    }

    /// 現在の末尾チャンクと書き込み位置を返す。バッチ登録中に
    /// チャンク境界判定を使い回すためのヒント。
    fn last_cursor(&self) -> Option<(u16, u32)> {
        let index = self.chunks.len().checked_sub(1)?;
        Some((index as u16, self.chunks[index].len() as u32))
    }

    /// 名前を格納して参照を返す。アリーナの上限を超えた場合は `None`。
    fn push(&mut self, name: &OsStr) -> Option<NameRef> {
        self.push_bytes(name.as_encoded_bytes())
    }

    /// バッチ全体の名前バイト列を 1 チャンクへまとめて追加し、
    /// 書き込み開始位置 (チャンク, オフセット) を返す。
    fn append_batch(&mut self, bytes: &[u8]) -> Option<(u16, u32)> {
        if bytes.len() > NAME_CHUNK_BYTES {
            return None;
        }
        let need_chunk = self
            .chunks
            .last()
            .is_none_or(|c| c.len() + bytes.len() > NAME_CHUNK_BYTES);
        if need_chunk {
            if self.chunks.len() >= MAX_NAME_CHUNKS {
                return None;
            }
            self.chunks.push(Vec::with_capacity(NAME_CHUNK_BYTES));
        }
        let chunk = self.chunks.len() - 1;
        let offset = self.chunks[chunk].len();
        if offset > u32::MAX as usize {
            return None;
        }
        self.chunks[chunk].extend_from_slice(bytes);
        Some((chunk as u16, offset as u32))
    }

    /// エンコード済みの名前バイト列を格納して参照を返す。
    fn push_bytes(&mut self, bytes: &[u8]) -> Option<NameRef> {
        if bytes.len() > u32::MAX as usize {
            return None;
        }
        let need_chunk = self
            .chunks
            .last()
            .is_none_or(|c| c.len() + bytes.len() > NAME_CHUNK_BYTES);
        if need_chunk {
            if self.chunks.len() >= MAX_NAME_CHUNKS {
                return None;
            }
            let cap = NAME_CHUNK_BYTES.max(bytes.len());
            self.chunks.push(Vec::with_capacity(cap));
        }
        let chunk = self.chunks.len() - 1;
        let offset = self.chunks[chunk].len();
        if offset > u32::MAX as usize {
            return None;
        }
        self.chunks[chunk].extend_from_slice(bytes);
        Some(NameRef {
            offset: offset as u32,
            len: bytes.len() as u32,
            chunk: chunk as u16,
        })
    }

    /// 参照を `OsStr` に戻す。
    fn get(&self, r: NameRef) -> &OsStr {
        let chunk = &self.chunks[r.chunk as usize];
        let start = r.offset as usize;
        let end = start.saturating_add(r.len as usize);
        let bytes = chunk.get(start..end).unwrap_or(&[]);
        // SAFETY: このアリーナには `OsStr::as_encoded_bytes()` の結果だけを
        // 格納しているため、`from_encoded_bytes_unchecked` の前提を満たす。
        unsafe { OsStr::from_encoded_bytes_unchecked(bytes) }
    }
}

/// ノードの識別情報を配列へ記録する。`UNKNOWN` は記録しない。
fn set_id_at(
    ids: &mut Vec<FileId>,
    id_links: &mut Vec<bool>,
    idx: u32,
    id: FileId,
    link_like: bool,
) {
    if !id.is_known() {
        return;
    }
    let i = idx as usize;
    if i >= ids.len() {
        ids.resize(i + 1, FileId::UNKNOWN);
    }
    if i >= id_links.len() {
        id_links.resize(i + 1, false);
    }
    ids[i] = id;
    id_links[i] = link_like;
}

/// 同じ親へ子をまとめて追加するためのバッチ。
///
/// 親の子リストはバッチの間だけ `Tree::children` から取り出して保持する。
/// 子を 1 件追加するたびに `HashMap` を参照し直さないよう、バッチ内の
/// 子ノード追加と ID 記録をこの型にまとめる。
pub struct ChildBatch<'a> {
    nodes: &'a mut NodeStore,
    names: &'a mut NameArena,
    children: &'a mut Vec<u32>,
    ids: &'a mut Vec<FileId>,
    id_links: &'a mut Vec<bool>,
    has_truncated: &'a mut bool,
    dir_indices: &'a mut Vec<u32>,
    parent: u32,
    max_nodes: u64,
    /// 名前アリーナ末尾のチャンクと書き込み位置。バッチ内では他の書き込みが
    /// ないため、チャンク境界の確認を 1 回の長さ比較に省略できる。
    name_cursor: Option<(u16, u32)>,
    /// バッチ名前一括追加の開始位置。設定中は名前を追加済み領域の
    /// 相対位置で参照する。
    name_batch: Option<(u16, u32)>,
    /// バッチ内の非ディレクトリ子の集計。Drop で親へ 1 回だけ加算する。
    sum_alloc: u64,
    sum_logical: u64,
    sum_files: u64,
    sum_dirs: u64,
}

impl Drop for ChildBatch<'_> {
    fn drop(&mut self) {
        if self.sum_alloc == 0 && self.sum_logical == 0 && self.sum_files == 0 && self.sum_dirs == 0
        {
            return;
        }
        let parent = &mut self.nodes[self.parent as usize];
        parent.total_alloc = parent.total_alloc.saturating_add(self.sum_alloc);
        parent.total_logical = parent.total_logical.saturating_add(self.sum_logical);
        parent.file_count = parent.file_count.saturating_add(self.sum_files);
        parent.dir_count = parent.dir_count.saturating_add(self.sum_dirs);
    }
}

impl ChildBatch<'_> {
    /// 名前バイト列をまとめてアリーナへ追加し、バッチ内の相対位置参照を
    /// 使えるようにする。1 チャンクに収まらない場合は false。
    pub(crate) fn begin_name_batch(&mut self, bytes: &[u8]) -> bool {
        self.name_batch = None;
        if self.nodes.len() as u64 >= self.max_nodes || self.nodes.len() >= u32::MAX as usize {
            return false;
        }
        match self.names.append_batch(bytes) {
            Some((chunk_index, offset)) => {
                self.name_batch = Some((chunk_index, offset));
                self.name_cursor = self.names.last_cursor();
                true
            }
            None => false,
        }
    }

    /// 子リスト容量をまとめて予約する。
    pub fn reserve(&mut self, additional: usize) {
        self.children.reserve(additional);
    }

    /// 子ノードを追加してインデックスを返す。
    /// 容量上限超過時は親に `truncated` を立てて `None` を返す。
    pub fn push(&mut self, name: &OsStr, node: Node) -> Option<u32> {
        self.push_bytes(name.as_encoded_bytes(), node)
    }

    /// エンコード済みの名前バイト列を使って子ノードを追加する。
    /// バッチ登録で `OsStr` への往復を避けるためのクレート内部経路。
    /// `bytes` は `OsStr::as_encoded_bytes()` の結果であること。
    pub(crate) fn push_bytes(&mut self, bytes: &[u8], mut node: Node) -> Option<u32> {
        if self.nodes.len() as u64 >= self.max_nodes || self.nodes.len() >= u32::MAX as usize {
            self.mark_truncated();
            return None;
        }
        let Some(name_ref) = self.write_name(bytes) else {
            self.mark_truncated();
            return None;
        };
        node.name = name_ref;
        self.finish_push(node)
    }

    /// `begin_name_batch` で追加済みの名前領域を `start` から参照して
    /// 子ノードを追加する。
    pub(crate) fn push_batch_item(
        &mut self,
        start: u32,
        bytes: &[u8],
        mut node: Node,
    ) -> Option<u32> {
        if self.nodes.len() as u64 >= self.max_nodes || self.nodes.len() >= u32::MAX as usize {
            self.mark_truncated();
            return None;
        }
        let name_ref = match self.name_batch {
            Some((chunk_index, base)) => {
                let Some(offset) = base.checked_add(start) else {
                    self.mark_truncated();
                    return None;
                };
                NameRef {
                    offset,
                    len: bytes.len() as u32,
                    chunk: chunk_index,
                }
            }
            None => {
                let Some(name_ref) = self.write_name(bytes) else {
                    self.mark_truncated();
                    return None;
                };
                name_ref
            }
        };
        node.name = name_ref;
        self.finish_push(node)
    }

    fn mark_truncated(&mut self) {
        self.nodes[self.parent as usize].truncated = true;
        *self.has_truncated = true;
    }

    fn write_name(&mut self, bytes: &[u8]) -> Option<NameRef> {
        match self.name_cursor {
            Some((chunk_index, offset))
                if bytes.len() <= NAME_CHUNK_BYTES
                    && (offset as usize) + bytes.len() <= NAME_CHUNK_BYTES =>
            {
                let chunk = &mut self.names.chunks[chunk_index as usize];
                debug_assert_eq!(chunk.len(), offset as usize);
                chunk.extend_from_slice(bytes);
                let len = bytes.len() as u32;
                self.name_cursor = Some((chunk_index, offset + len));
                Some(NameRef {
                    offset,
                    len,
                    chunk: chunk_index,
                })
            }
            _ => {
                let name_ref = self.names.push_bytes(bytes)?;
                self.name_cursor = self.names.last_cursor();
                Some(name_ref)
            }
        }
    }

    fn finish_push(&mut self, node: Node) -> Option<u32> {
        let idx = self.nodes.len() as u32;
        if node.kind == NodeKind::Dir {
            self.nodes.push(node);
            self.dir_indices.push(idx);
            self.sum_dirs = self.sum_dirs.saturating_add(1);
        } else {
            self.sum_alloc = self.sum_alloc.saturating_add(node.total_alloc);
            self.sum_logical = self.sum_logical.saturating_add(node.total_logical);
            self.sum_files = self.sum_files.saturating_add(node.file_count);
            self.nodes.push(node);
        }
        self.children.push(idx);
        Some(idx)
    }

    /// ノードの識別情報を記録する。`UNKNOWN` は記録しない。
    pub fn set_id(&mut self, idx: u32, id: FileId, link_like: bool) {
        set_id_at(self.ids, self.id_links, idx, id, link_like);
    }
}

/// `with_children_batch` の終了時に親の子リストを戻す。パニック時も戻す。
struct ChildrenRestore<'a> {
    children: &'a mut HashMap<u32, Vec<u32>>,
    parent: u32,
    existed: bool,
    kids: Vec<u32>,
}

impl Drop for ChildrenRestore<'_> {
    fn drop(&mut self) {
        if self.existed || !self.kids.is_empty() {
            let kids = std::mem::take(&mut self.kids);
            self.children.insert(self.parent, kids);
        }
    }
}

/// アリーナ方式のツリーノード。インデックス (u32) で参照する。
pub struct Node {
    name: NameRef,
    pub parent: u32,
    pub kind: NodeKind,
    /// ファイル/その他のノード自体のサイズ。ディレクトリは 0。
    pub own_alloc: u64,
    pub own_logical: u64,
    /// 集計後のサブツリー合計。
    pub total_alloc: u64,
    pub total_logical: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub err_count: u32,
    pub mtime: i64,
    pub depth: u16,
    /// max_depth / max_nodes により子が省略されたことを示す。
    pub truncated: bool,
}

impl Node {
    pub fn dir(parent: u32, depth: u16, mtime: i64) -> Node {
        Node {
            name: NameRef::EMPTY,
            parent,
            kind: NodeKind::Dir,
            own_alloc: 0,
            own_logical: 0,
            total_alloc: 0,
            total_logical: 0,
            file_count: 0,
            dir_count: 0,
            err_count: 0,
            mtime,
            depth,
            truncated: false,
        }
    }

    pub fn file(parent: u32, depth: u16, alloc: u64, logical: u64, mtime: i64) -> Node {
        Node {
            name: NameRef::EMPTY,
            parent,
            kind: NodeKind::File,
            own_alloc: alloc,
            own_logical: logical,
            total_alloc: alloc,
            total_logical: logical,
            file_count: 1,
            dir_count: 0,
            err_count: 0,
            mtime,
            depth,
            truncated: false,
        }
    }

    pub fn other(parent: u32, depth: u16, alloc: u64, logical: u64, mtime: i64) -> Node {
        Node {
            name: NameRef::EMPTY,
            parent,
            kind: NodeKind::Other,
            own_alloc: alloc,
            own_logical: logical,
            total_alloc: alloc,
            total_logical: logical,
            file_count: 0,
            dir_count: 0,
            err_count: 0,
            mtime,
            depth,
            truncated: false,
        }
    }

    /// 走査しない実ディレクトリ (-x 境界・ネットワークFSなど)。
    /// 中身を調べていないためサイズは 0。
    pub fn blocked(parent: u32, depth: u16, mtime: i64) -> Node {
        Node {
            name: NameRef::EMPTY,
            parent,
            kind: NodeKind::Blocked,
            own_alloc: 0,
            own_logical: 0,
            total_alloc: 0,
            total_logical: 0,
            file_count: 0,
            dir_count: 0,
            err_count: 0,
            mtime,
            depth,
            truncated: false,
        }
    }
}

/// 1 チャンクあたりのノード数。
const NODE_CHUNK_SHIFT: usize = 15;
const NODE_CHUNK_SIZE: usize = 1 << NODE_CHUNK_SHIFT;
const NODE_CHUNK_MASK: usize = NODE_CHUNK_SIZE - 1;

/// ノードを固定サイズのチャンクに分けて保持する。
///
/// 単一の `Vec` を伸長すると、追記途中の再確保で既存ノード全体のコピーが
/// 走査ロック内に発生する。チャンクを追加する方式にして大規模なコピーを避ける。
pub struct NodeStore {
    chunks: Vec<Vec<Node>>,
    len: usize,
}

impl NodeStore {
    fn new() -> Self {
        NodeStore {
            chunks: Vec::new(),
            len: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn push(&mut self, node: Node) {
        let idx = self.len;
        if idx & NODE_CHUNK_MASK == 0 {
            self.chunks.push(Vec::with_capacity(NODE_CHUNK_SIZE));
        }
        self.chunks
            .last_mut()
            .expect("node chunk must exist")
            .push(node);
        self.len = idx + 1;
    }

    fn get(&self, idx: usize) -> Option<&Node> {
        self.chunks
            .get(idx >> NODE_CHUNK_SHIFT)
            .and_then(|chunk| chunk.get(idx & NODE_CHUNK_MASK))
    }

    fn iter(&self) -> impl Iterator<Item = &Node> {
        self.chunks.iter().flat_map(|chunk| chunk.iter())
    }
}

impl Index<usize> for NodeStore {
    type Output = Node;

    fn index(&self, idx: usize) -> &Node {
        &self.chunks[idx >> NODE_CHUNK_SHIFT][idx & NODE_CHUNK_MASK]
    }
}

impl IndexMut<usize> for NodeStore {
    fn index_mut(&mut self, idx: usize) -> &mut Node {
        &mut self.chunks[idx >> NODE_CHUNK_SHIFT][idx & NODE_CHUNK_MASK]
    }
}

pub struct Tree {
    pub nodes: NodeStore,
    pub root: u32,
    /// ディレクトリ番号 → 子ノード番号。
    ///
    /// 子を持つのはディレクトリだけなので、`Node` に `Vec` を持たせず
    /// ディレクトリ分だけを疎に保持する (ファイル 1 件あたり 24 バイトの削減)。
    children: HashMap<u32, Vec<u32>>,
    /// ファイル名のアリーナ。ノードは `NameRef` だけを持つ。
    names: NameArena,
    /// 削除時の同一性検証用のファイル ID。`--allow-delete` 時だけ設定する。
    /// 空のときは全ノードが `FileId::UNKNOWN` として扱われる。
    ids: Vec<FileId>,
    /// 走査時にリンク / リパースポイントだったか。ID 再利用時の種類変更を検出する。
    id_links: Vec<bool>,
    /// 共有ブロック集計の要約。`--shared-blocks` 無効時は disabled。
    pub shared_blocks: crate::scan::shared::SharedBlockSummary,
    /// ノード単位の `shared_once`。`--shared-blocks` 適用時だけ設定する。
    pub shared_once: Option<Vec<u64>>,
    /// 共有範囲を持つノード。削除後の再スキャン判定に使う。
    pub shared_nodes: Vec<u32>,
    /// ルート以外のディレクトリノード番号 (作成順)。
    dir_indices: Vec<u32>,
    /// いずれかのノードで truncated が立ったか。
    has_truncated: bool,
}

impl Tree {
    pub fn with_root(name: &OsStr, mtime: i64) -> Tree {
        let mut names = NameArena::new();
        let name_ref = names.push(name).unwrap_or(NameRef::EMPTY);
        let mut root_node = Node::dir(u32::MAX, 0, mtime);
        root_node.name = name_ref;
        let mut nodes = NodeStore::new();
        nodes.push(root_node);
        Tree {
            nodes,
            root: 0,
            children: HashMap::new(),
            names,
            ids: Vec::new(),
            id_links: Vec::new(),
            shared_blocks: crate::scan::shared::SharedBlockSummary::disabled(),
            shared_once: None,
            shared_nodes: Vec::new(),
            dir_indices: Vec::new(),
            has_truncated: false,
        }
    }

    /// ディレクトリ `idx` の子ノード一覧。子を持たない場合は空スライス。
    pub fn children(&self, idx: u32) -> &[u32] {
        self.children.get(&idx).map(|c| c.as_slice()).unwrap_or(&[])
    }

    /// ノードのファイル名。
    pub fn name(&self, idx: u32) -> &OsStr {
        self.names.get(self.nodes[idx as usize].name)
    }

    /// ノードの識別情報を記録する。`UNKNOWN` は記録しない。
    pub fn set_id(&mut self, idx: u32, id: FileId, link_like: bool) {
        set_id_at(&mut self.ids, &mut self.id_links, idx, id, link_like);
    }

    /// ノードの識別情報を返す。未収集・範囲外は `UNKNOWN`。
    pub fn id(&self, idx: u32) -> FileId {
        self.ids
            .get(idx as usize)
            .copied()
            .unwrap_or(FileId::UNKNOWN)
    }

    /// 走査時にリンク / リパースポイントだったか。未収集・範囲外は false。
    pub fn id_link_like(&self, idx: u32) -> bool {
        self.id_links.get(idx as usize).copied().unwrap_or(false)
    }

    pub fn node(&self, i: u32) -> &Node {
        &self.nodes[i as usize]
    }

    /// `-x` / `--local-only` などで走査対象外にしたフォルダ数。
    pub fn blocked_count(&self) -> u64 {
        self.nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Blocked)
            .count() as u64
    }

    /// バッチ登録前にノード領域をまとめて予約する。
    pub fn reserve_nodes(&mut self, _additional: usize) {
        // チャンクを追加する方式では既存ノードのコピーを伴う再確保がない。
    }

    /// バッチ登録前に子リストの容量をまとめて予約する。
    ///
    /// ディレクトリごとの `Vec` を 1 件ずつ grow させると、Tree ロックを
    /// 保持したまま何度も再確保する。バッチ件数をまとめて予約する。
    pub fn reserve_children(&mut self, parent: u32, additional: usize) {
        self.children.entry(parent).or_default().reserve(additional);
    }

    /// 同じ親へ子ノードをまとめて追加する間、親の子リストを 1 回だけ
    /// 取り出して `ChildBatch` として渡す。
    ///
    /// 子リストは `Self::children` から外し、バッチ終了時 (パニック時も
    /// `Drop` で) 元の親へ戻す。途中で上限に達した場合も、それまでに
    /// 追加した子は残したまま戻す。
    pub fn with_children_batch<R>(
        &mut self,
        parent: u32,
        max_nodes: u64,
        f: impl FnOnce(&mut ChildBatch<'_>) -> R,
    ) -> R {
        let Tree {
            nodes,
            names,
            children,
            ids,
            id_links,
            dir_indices,
            has_truncated,
            ..
        } = self;
        let previous = children.remove(&parent);
        let existed = previous.is_some();
        let kids = previous.unwrap_or_default();
        let mut restore = ChildrenRestore {
            children,
            parent,
            existed,
            kids,
        };
        let name_cursor = names.last_cursor();
        let result = {
            let mut batch = ChildBatch {
                nodes,
                names,
                children: &mut restore.kids,
                ids,
                id_links,
                has_truncated,
                dir_indices,
                parent,
                max_nodes,
                name_cursor,
                name_batch: None,
                sum_alloc: 0,
                sum_logical: 0,
                sum_files: 0,
                sum_dirs: 0,
            };
            f(&mut batch)
        };
        drop(restore);
        result
    }

    /// 子ノードを追加してそのインデックスを返す。容量上限超過時は親に
    /// truncated を立てて None を返す。
    /// ノード番号は u32 のため、u32::MAX を超える件数は保持できない。
    ///
    /// 名前はこの時点でアリーナへ格納する。アリーナの上限を超えた場合も
    /// 親に `truncated` を立てて None を返す (黙って名前を失わない)。
    pub fn push_child_capped(
        &mut self,
        parent: u32,
        name: &OsStr,
        node: Node,
        max_nodes: u64,
    ) -> Option<u32> {
        if self.nodes.len() as u64 >= max_nodes || self.nodes.len() >= u32::MAX as usize {
            self.nodes[parent as usize].truncated = true;
            self.has_truncated = true;
            return None;
        }
        let Some(name_ref) = self.names.push(name) else {
            self.nodes[parent as usize].truncated = true;
            self.has_truncated = true;
            return None;
        };
        let idx = self.nodes.len() as u32;
        let mut node = node;
        node.name = name_ref;
        if node.kind == NodeKind::Dir {
            self.nodes.push(node);
            self.dir_indices.push(idx);
            let parent_node = &mut self.nodes[parent as usize];
            parent_node.dir_count = parent_node.dir_count.saturating_add(1);
        } else {
            let (ta, tl, fc, dc) = (
                node.total_alloc,
                node.total_logical,
                node.file_count,
                node.dir_count,
            );
            self.nodes.push(node);
            let parent_node = &mut self.nodes[parent as usize];
            parent_node.total_alloc = parent_node.total_alloc.saturating_add(ta);
            parent_node.total_logical = parent_node.total_logical.saturating_add(tl);
            parent_node.file_count = parent_node.file_count.saturating_add(fc);
            parent_node.dir_count = parent_node.dir_count.saturating_add(dc);
        }
        self.children.entry(parent).or_default().push(idx);
        Some(idx)
    }

    /// ノードを親から外し、祖先の集計値から差し引く。
    ///
    /// アリーナ内のノード自体は残るが、親から参照されなくなる。
    /// ルートや範囲外のインデックスは変更せず false を返す。
    pub fn detach(&mut self, idx: u32) -> bool {
        if idx == self.root || idx as usize >= self.nodes.len() {
            return false;
        }
        let (parent, kind, ta, tl, fc, dc) = {
            let n = &self.nodes[idx as usize];
            if n.parent == u32::MAX {
                return false;
            }
            (
                n.parent,
                n.kind,
                n.total_alloc,
                n.total_logical,
                n.file_count,
                n.dir_count,
            )
        };
        {
            let Some(children) = self.children.get_mut(&parent) else {
                return false;
            };
            if !children.contains(&idx) {
                return false;
            }
            children.retain(|&c| c != idx);
        }
        let dir_delta = dc + u64::from(kind == NodeKind::Dir);
        let mut cur = parent;
        loop {
            let n = &mut self.nodes[cur as usize];
            n.total_alloc = n.total_alloc.saturating_sub(ta);
            n.total_logical = n.total_logical.saturating_sub(tl);
            n.file_count = n.file_count.saturating_sub(fc);
            n.dir_count = n.dir_count.saturating_sub(dir_delta);
            if cur == self.root {
                break;
            }
            if n.parent == u32::MAX {
                break;
            }
            cur = n.parent;
        }
        if kind == NodeKind::Dir {
            self.dir_indices.retain(|&i| i != idx);
        }
        true
    }

    /// ハードリンクの計上先を残存ノードへ移す。`idx` 自身と祖先の
    /// `total_alloc` を加算する。ルートや範囲外は変更せず false を返す。
    pub fn add_alloc(&mut self, idx: u32, amount: u64) -> bool {
        if amount == 0 || idx == self.root || idx as usize >= self.nodes.len() {
            return false;
        }
        self.nodes[idx as usize].own_alloc =
            self.nodes[idx as usize].own_alloc.saturating_add(amount);
        let mut cur = idx;
        loop {
            let n = &mut self.nodes[cur as usize];
            n.total_alloc = n.total_alloc.saturating_add(amount);
            if cur == self.root || n.parent == u32::MAX {
                break;
            }
            cur = n.parent;
        }
        true
    }

    /// ファイル 1 件の割当合計を更新し、直属の親ディレクトリの合計も
    /// 差分だけ調整する。祖先ディレクトリは `aggregate` で伝播する。
    pub(crate) fn set_file_alloc(&mut self, idx: u32, value: u64) {
        let (parent, old_total) = {
            let node = &mut self.nodes[idx as usize];
            let old = node.total_alloc;
            node.own_alloc = value;
            node.total_alloc = value;
            (node.parent, old)
        };
        if old_total == value || parent == u32::MAX {
            return;
        }
        let parent_node = &mut self.nodes[parent as usize];
        if value > old_total {
            parent_node.total_alloc = parent_node.total_alloc.saturating_add(value - old_total);
        } else {
            parent_node.total_alloc = parent_node.total_alloc.saturating_sub(old_total - value);
        }
    }

    /// いずれかのノードで truncated が立っているか。
    pub fn is_truncated(&self) -> bool {
        self.has_truncated
    }

    /// 指定ノードに truncated を立てる。
    pub fn mark_truncated(&mut self, idx: u32) {
        self.nodes[idx as usize].truncated = true;
        self.has_truncated = true;
    }

    /// ディレクトリノードの合計を親へ伝播する。
    ///
    /// 非ディレクトリ子の合計は追加時に直属の親へ加算済みなので、
    /// ディレクトリノードだけを作成順の逆 (子から親) に処理する。
    pub fn aggregate(&mut self) {
        let Tree {
            nodes, dir_indices, ..
        } = self;
        for &idx in dir_indices.iter().rev() {
            let (parent, ta, tl, fc, dc) = {
                let n = &nodes[idx as usize];
                (
                    n.parent,
                    n.total_alloc,
                    n.total_logical,
                    n.file_count,
                    n.dir_count,
                )
            };
            if parent == u32::MAX {
                continue;
            }
            let n = &mut nodes[parent as usize];
            n.total_alloc = n.total_alloc.saturating_add(ta);
            n.total_logical = n.total_logical.saturating_add(tl);
            n.file_count = n.file_count.saturating_add(fc);
            n.dir_count = n.dir_count.saturating_add(dc);
        }
    }

    /// `shared_once` の子を親へ加算する。ファイルノードの値は変更しない。
    pub fn aggregate_shared_once(&mut self) {
        let Tree {
            nodes,
            children,
            shared_once,
            ..
        } = self;
        let Some(values) = shared_once.as_mut() else {
            return;
        };
        for key in directory_indices_desc(nodes, children) {
            let Some(kids) = children.get(&key) else {
                continue;
            };
            let mut sum = 0u64;
            for &child in kids {
                sum = sum.saturating_add(values[child as usize]);
            }
            values[key as usize] = values[key as usize].saturating_add(sum);
        }
    }
}

/// 子リストを持つディレクトリノードの一覧を、ノード番号の降順で返す。
///
/// 走査木は親が子より小さい番号なので、降順なら子の集計後に親を処理できる。
/// ファイルノードを 1 件ずつ確認する全体走査を避ける。
fn directory_indices_desc(nodes: &NodeStore, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut dirs: Vec<u32> = children
        .keys()
        .copied()
        .filter(|&idx| {
            nodes
                .get(idx as usize)
                .is_some_and(|node| node.kind == NodeKind::Dir)
        })
        .collect();
    dirs.sort_unstable_by(|a, b| b.cmp(a));
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_ids_are_unknown_until_set() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        assert_eq!(t.id(0), FileId::UNKNOWN);
        assert_eq!(t.id(99), FileId::UNKNOWN);

        let id = FileId::new(1, 2, IdentitySource::UnixDevIno);
        t.set_id(0, id, false);
        assert_eq!(t.id(0), id);
        assert!(!t.id_link_like(0));
        assert_eq!(t.id(99), FileId::UNKNOWN);

        // 同じ数値でも取得源が違えば別の ID として扱う。
        let other_source = FileId::new(id.volume, id.index, IdentitySource::WindowsFileIndex64);
        assert_ne!(id, other_source);
        assert!(!FileId::new(1, 2, IdentitySource::Unknown).is_known());

        // リンク種別も記録する。
        t.set_id(0, id, true);
        assert!(t.id_link_like(0));

        // UNKNOWN は記録しない。
        t.set_id(0, FileId::UNKNOWN, false);
        assert_eq!(t.id(0), id);
        assert!(t.id_link_like(0));
    }

    #[test]
    fn node_layout_stays_compact() {
        // repr(Rust) のレイアウトは ABI 保証がないため等値では固定しない。
        // 名前をアリーナへ移した状態 (実測 80 B) を保つための上限。
        let size = std::mem::size_of::<Node>();
        assert!(size <= 84, "Node が大きくなりすぎています: {size}");
    }

    #[test]
    fn names_are_preserved_across_chunks() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let long = "x".repeat(300);
        let mut expected = Vec::new();
        for i in 0..5000 {
            let name = format!("{i}-{long}");
            let idx = t
                .push_child_capped(0, OsStr::new(&name), Node::file(0, 1, 1, 1, 0), 10_000)
                .unwrap();
            expected.push((idx, name));
        }
        // 1 MiB のチャンクをまたいでも名前が壊れない。
        for (idx, name) in expected {
            assert_eq!(t.name(idx).to_string_lossy(), name);
        }
        assert_eq!(t.name(0), OsStr::new("root"));
    }

    #[test]
    fn children_batch_push_bytes_preserves_names_across_chunks() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let long = "x".repeat(NAME_CHUNK_BYTES + 1);
        let complete = t.with_children_batch(0, 100, |batch| {
            batch
                .push_bytes(b"alpha", Node::file(0, 1, 1, 1, 0))
                .unwrap();
            batch
                .push(OsStr::new(&long), Node::file(0, 1, 2, 2, 0))
                .unwrap();
            batch
                .push_bytes(b"omega", Node::file(0, 1, 3, 3, 0))
                .unwrap();
            true
        });
        assert!(complete);
        assert_eq!(t.name(1), OsStr::new("alpha"));
        assert_eq!(t.name(2), OsStr::new(&long));
        assert_eq!(t.name(3), OsStr::new("omega"));
    }

    #[test]
    fn children_batch_bulk_names_preserves_offsets_and_falls_back() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let complete = t.with_children_batch(0, 100, |batch| {
            assert!(batch.begin_name_batch(b"alphabeta"));
            let a = batch
                .push_batch_item(0, b"alpha", Node::file(0, 1, 1, 1, 0))
                .unwrap();
            let b = batch
                .push_batch_item(5, b"beta", Node::file(0, 1, 2, 2, 0))
                .unwrap();
            let huge = vec![b'x'; NAME_CHUNK_BYTES + 1];
            assert!(!batch.begin_name_batch(&huge));
            let c = batch
                .push_batch_item(0, b"gamma", Node::file(0, 1, 3, 3, 0))
                .unwrap();
            let _ = (a, b, c);
            true
        });
        assert!(complete);
        assert_eq!(t.name(1), OsStr::new("alpha"));
        assert_eq!(t.name(2), OsStr::new("beta"));
        assert_eq!(t.name(3), OsStr::new("gamma"));
    }

    #[test]
    fn node_store_spans_chunks() {
        let mut store = NodeStore::new();
        let total = NODE_CHUNK_SIZE + 10;
        for i in 0..total {
            store.push(Node::file(0, 1, i as u64, 0, 0));
        }
        assert_eq!(store.len(), total);
        assert!(!store.is_empty());
        assert_eq!(store[0].own_alloc, 0);
        assert_eq!(
            store[NODE_CHUNK_SIZE - 1].own_alloc,
            (NODE_CHUNK_SIZE - 1) as u64
        );
        assert_eq!(store[NODE_CHUNK_SIZE].own_alloc, NODE_CHUNK_SIZE as u64);
        assert_eq!(store[total - 1].own_alloc, (total - 1) as u64);
        assert_eq!(store.iter().count(), total);
        assert!(store.get(total).is_none());
    }

    #[test]
    fn set_file_alloc_adjusts_parent_before_aggregate() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let d = t
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        let f = t
            .push_child_capped(d, OsStr::new("a"), Node::file(d, 2, 100, 100, 0), 100)
            .unwrap();
        t.set_file_alloc(f, 40);
        assert_eq!(t.node(f).total_alloc, 40);
        assert_eq!(t.node(d).total_alloc, 40);
        t.aggregate();
        assert_eq!(t.node(0).total_alloc, 40);
        assert_eq!(t.node(0).file_count, 1);
        assert_eq!(t.node(0).dir_count, 1);
    }

    #[test]
    fn aggregate_sums_subtree() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let d = t
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        t.push_child_capped(d, OsStr::new("a"), Node::file(d, 2, 100, 100, 0), 100)
            .unwrap();
        t.push_child_capped(d, OsStr::new("b"), Node::file(d, 2, 200, 200, 0), 100)
            .unwrap();
        t.push_child_capped(0, OsStr::new("c"), Node::file(0, 1, 50, 50, 0), 100)
            .unwrap();
        t.aggregate();
        let root = t.node(0);
        assert_eq!(root.total_alloc, 350);
        assert_eq!(root.total_logical, 350);
        assert_eq!(root.file_count, 3);
        assert_eq!(root.dir_count, 1);
        let sub = t.node(d);
        assert_eq!(sub.total_alloc, 300);
        assert_eq!(sub.file_count, 2);
    }

    #[test]
    fn detach_updates_ancestor_totals_and_children() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let d = t
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        let a = t
            .push_child_capped(d, OsStr::new("a"), Node::file(d, 2, 100, 120, 0), 100)
            .unwrap();
        t.push_child_capped(d, OsStr::new("b"), Node::file(d, 2, 200, 220, 0), 100)
            .unwrap();
        t.push_child_capped(0, OsStr::new("c"), Node::file(0, 1, 50, 50, 0), 100)
            .unwrap();
        t.aggregate();

        assert!(t.detach(a));
        assert!(!t.children(d).contains(&a));
        assert_eq!(t.node(d).total_alloc, 200);
        assert_eq!(t.node(d).total_logical, 220);
        assert_eq!(t.node(d).file_count, 1);
        assert_eq!(t.node(0).total_alloc, 250);
        assert_eq!(t.node(0).total_logical, 270);
        assert_eq!(t.node(0).file_count, 2);
        assert_eq!(t.node(0).dir_count, 1);

        // ディレクトリを外すと、自身の分も祖先から減る。
        assert!(t.detach(d));
        assert_eq!(t.node(0).total_alloc, 50);
        assert_eq!(t.node(0).total_logical, 50);
        assert_eq!(t.node(0).file_count, 1);
        assert_eq!(t.node(0).dir_count, 0);
        assert!(!t.children(0).contains(&d));
    }

    #[test]
    fn detach_refuses_root_and_out_of_range() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        assert!(!t.detach(0));
        assert!(!t.detach(99));
        assert_eq!(t.children(0).len(), 0);
    }

    #[test]
    fn add_alloc_updates_own_and_ancestors() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let d = t
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        let f = t
            .push_child_capped(d, OsStr::new("a"), Node::file(d, 2, 0, 10, 0), 100)
            .unwrap();
        t.aggregate();
        assert_eq!(t.node(0).total_alloc, 0);

        assert!(t.add_alloc(f, 100));
        assert_eq!(t.node(f).own_alloc, 100);
        assert_eq!(t.node(f).total_alloc, 100);
        assert_eq!(t.node(d).total_alloc, 100);
        assert_eq!(t.node(0).total_alloc, 100);

        assert!(!t.add_alloc(0, 50), "ルートは対象外");
        assert!(!t.add_alloc(99, 50), "範囲外は対象外");
    }

    #[test]
    fn cap_marks_truncated() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let n = t.push_child_capped(0, OsStr::new("a"), Node::file(0, 1, 1, 1, 0), 2);
        assert!(n.is_some());
        let n2 = t.push_child_capped(0, OsStr::new("b"), Node::file(0, 1, 1, 1, 0), 2);
        assert!(n2.is_none());
        assert!(t.node(0).truncated);
        assert!(t.is_truncated());
    }

    #[test]
    fn blocked_is_not_counted_as_dir() {
        // 走査していないディレクトリなので、集計にはディレクトリ数・サイズと
        // して現れない。
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let b = t
            .push_child_capped(0, OsStr::new("other-fs"), Node::blocked(0, 1, 0), 100)
            .unwrap();
        t.push_child_capped(0, OsStr::new("a"), Node::file(0, 1, 10, 10, 0), 100)
            .unwrap();
        t.aggregate();
        assert_eq!(t.blocked_count(), 1);
        assert_eq!(t.node(b).kind, NodeKind::Blocked);
        assert_eq!(t.node(b).total_alloc, 0);
        assert_eq!(t.node(b).file_count, 0);
        assert_eq!(t.node(0).dir_count, 0);
        assert_eq!(t.node(0).file_count, 1);
        // detach しても祖先の集計は変化しない (中身を持たないため)。
        assert!(t.detach(b));
        assert_eq!(t.node(0).total_alloc, 10);
    }

    #[test]
    fn children_batch_appends_to_existing_list_and_caps() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let existing = t
            .push_child_capped(0, OsStr::new("old"), Node::file(0, 1, 1, 1, 0), 100)
            .unwrap();
        let id = FileId::unix(1, 2);
        let mut added = Vec::new();
        let complete = t.with_children_batch(0, 4, |batch| {
            batch.reserve(3);
            let a = batch
                .push(OsStr::new("a"), Node::file(0, 1, 10, 10, 0))
                .unwrap();
            batch.set_id(a, id, false);
            added.push(a);
            let b = batch
                .push(OsStr::new("b"), Node::file(0, 1, 20, 20, 0))
                .unwrap();
            added.push(b);
            batch
                .push(OsStr::new("c"), Node::file(0, 1, 30, 30, 0))
                .is_some()
        });
        assert!(!complete);
        assert_eq!(t.children(0), &[existing, added[0], added[1]]);
        assert_eq!(t.name(added[0]), OsStr::new("a"));
        assert_eq!(t.name(added[1]), OsStr::new("b"));
        assert_eq!(t.id(added[0]), id);
        assert_eq!(t.nodes.len(), 4);
        assert!(t.node(0).truncated);
    }

    #[test]
    fn children_batch_restores_parent_on_panic() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let old = t
            .push_child_capped(0, OsStr::new("old"), Node::file(0, 1, 1, 1, 0), 100)
            .unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            t.with_children_batch(0, 100, |batch| {
                let new = batch
                    .push(OsStr::new("new"), Node::file(0, 1, 2, 2, 0))
                    .unwrap();
                assert_eq!(new, old + 1);
                panic!("injected panic inside batch");
            });
        }));
        assert!(result.is_err());
        assert_eq!(t.children(0), &[old, old + 1]);
        assert_eq!(t.name(old + 1), OsStr::new("new"));
    }

    #[test]
    fn children_batch_without_children_does_not_keep_empty_entry() {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let complete = t.with_children_batch(0, 1, |batch| {
            batch
                .push(OsStr::new("a"), Node::file(0, 1, 1, 1, 0))
                .is_some()
        });
        assert!(!complete);
        assert!(t.children(0).is_empty());
        assert!(t.node(0).truncated);
        assert!(t.is_truncated());
        assert_eq!(t.nodes.len(), 1);
    }
}
