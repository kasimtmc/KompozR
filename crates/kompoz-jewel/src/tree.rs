//! Jewel's `Tree` and `buildTree`: elements made as a builder's block says, a node's children made when they are
//! first asked for (a big tree — a disk — built as it is looked at).

use kompoz_foundation::lazy::layout::LazyKey;
use kompoz_runtime::{SavedValue, named};
use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::ops::Deref;
use std::rc::{Rc, Weak};

/// A tree of `T` (Jewel's `Tree<T>`): its roots, each a leaf or a node of children. Clones are the same tree.
pub struct Tree<T> {
    roots: Rc<Vec<TreeElement<T>>>,
}

impl<T: 'static> Clone for Tree<T> {
    fn clone(&self) -> Self {
        Tree { roots: self.roots.clone() }
    }
}

impl<T: 'static> PartialEq for Tree<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.roots, &other.roots)
    }
}

impl<T: 'static> Tree<T> {
    /// Its roots.
    pub fn roots(&self) -> Vec<TreeElement<T>> {
        self.roots.as_ref().clone()
    }

    /// Whether it has no element.
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }
}

/// What an element is: its data, its id (what a [`crate::TreeState`] keeps), its depth (0 for a root).
pub struct TreeElementData<T> {
    pub data: T,
    pub id: LazyKey,
    pub depth: i32,
    /// Where it is among its parent's children (or the roots).
    pub child_index: i32,
    parent: Weak<TreeElementData<T>>,
    this: Weak<TreeElementData<T>>,
    node: bool,
    children: RefCell<Option<Vec<TreeElement<T>>>>,
    generator: Option<Rc<dyn Fn(&mut TreeBuilder<T>)>>,
}

/// An element of a tree (Jewel's `Tree.Element<T>`: a `Leaf` or a `Node`): its `data`, `id` and `depth` read
/// through it. Clones are the same element.
pub struct TreeElement<T>(Rc<TreeElementData<T>>);

impl<T: 'static> Clone for TreeElement<T> {
    fn clone(&self) -> Self {
        TreeElement(self.0.clone())
    }
}

impl<T: 'static> PartialEq for TreeElement<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: 'static> Deref for TreeElement<T> {
    type Target = TreeElementData<T>;
    fn deref(&self) -> &TreeElementData<T> {
        &self.0
    }
}

impl<T: fmt::Debug + 'static> fmt::Debug for TreeElement<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({:?})", if self.0.node { "Node" } else { "Leaf" }, self.0.data)
    }
}

impl<T: Clone + 'static> TreeElement<T> {
    /// Its data (Kotlin's `element.data`; Rust's field `element.data` without a clone).
    pub fn data(&self) -> T {
        self.0.data.clone()
    }
}

impl<T: 'static> TreeElement<T> {
    /// Its id (Kotlin's `element.id`).
    pub fn id(&self) -> LazyKey {
        self.0.id.clone()
    }

    /// Its depth: 0 for a root (Kotlin's `element.depth`).
    pub fn depth(&self) -> i32 {
        self.0.depth
    }

    /// The node it is in (none for a root).
    pub fn parent(&self) -> Option<TreeElement<T>> {
        self.0.parent.upgrade().map(TreeElement)
    }

    /// Whether it is a node (Jewel's `Tree.Element.Node`): it has children, opened and closed.
    pub fn is_node(&self) -> bool {
        self.0.node
    }

    /// Whether it is a leaf (Jewel's `Tree.Element.Leaf`).
    pub fn is_leaf(&self) -> bool {
        !self.0.node
    }

    /// A node's children: its block runs the first time they are asked for (only once: a block asking again gets
    /// none of them yet). A leaf's: none.
    pub fn children(&self) -> Vec<TreeElement<T>> {
        if !self.0.node {
            return Vec::new();
        }
        if let Some(made) = self.0.children.borrow().as_ref() {
            return made.clone();
        }
        *self.0.children.borrow_mut() = Some(Vec::new()); // (first: a block that asks again doesn't run twice)
        let mut builder = TreeBuilder { elements: Vec::new(), parent: self.0.this.clone(), depth: self.0.depth + 1 };
        if let Some(generate) = &self.0.generator {
            generate(&mut builder);
        }
        *self.0.children.borrow_mut() = Some(builder.elements.clone());
        builder.elements
    }
}

/// What `build_tree`'s block (and a node's) adds elements with (Jewel's `TreeGeneratorScope`).
pub struct TreeBuilder<T> {
    elements: Vec<TreeElement<T>>,
    parent: Weak<TreeElementData<T>>,
    depth: i32,
}

/// An element's place in its tree, by the child indices from its root: the id of an element whose data isn't a key.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct TreePath(Vec<i32>);

impl From<TreePath> for SavedValue {
    fn from(path: TreePath) -> SavedValue {
        SavedValue::list(path.0.into_iter().map(|i| SavedValue::Int(i as i64)))
    }
}

impl<T: 'static> TreeBuilder<T> {
    fn add(&mut self, data: T, id: Option<LazyKey>, generator: Option<Rc<dyn Fn(&mut TreeBuilder<T>)>>) {
        let child_index = self.elements.len() as i32;
        let id = id.unwrap_or_else(|| default_id(&data, &self.parent, child_index));
        let (parent, depth, node) = (self.parent.clone(), self.depth, generator.is_some());
        let element = Rc::new_cyclic(|this| TreeElementData {
            data,
            id,
            depth,
            child_index,
            parent,
            this: this.clone(),
            node,
            children: RefCell::new(None),
            generator,
        });
        self.elements.push(TreeElement(element));
    }
}

#[named]
impl<T> TreeBuilder<T>
where
    T: 'static,
{
    /// A node of `data`, its children made by `children` when it is first opened (Jewel's `addNode`). Its id is
    /// `id`, else its data where that is a string, a number, a character or a boolean (Jewel's `id = data`), else
    /// its place in the tree. The ids of a tree's elements must differ.
    ///
    /// Kotlin: `addNode(data: T, id: Any = data, childrenGenerator: TreeGeneratorScope<T>.() -> Unit)`
    pub fn add_node(
        &mut self,
        data: T,
        #[default(None)] id: Option<LazyKey>,
        children_generator: impl Fn(&mut TreeBuilder<T>) + 'static,
    ) {
        self.add(data, id, Some(Rc::new(children_generator)));
    }

    /// A leaf of `data` (Jewel's `addLeaf`), its id as `add_node`'s.
    ///
    /// Kotlin: `addLeaf(data: T, id: Any = data)`
    pub fn add_leaf(&mut self, data: T, #[default(None)] id: Option<LazyKey>) {
        self.add(data, id, None);
    }
}

/// An element's id when none is given: its data as a key where it can be one, else its path.
fn default_id<T: 'static>(data: &T, parent: &Weak<TreeElementData<T>>, child_index: i32) -> LazyKey {
    let any = data as &dyn Any;
    macro_rules! as_key {
        ($($t:ty)*) => {$(
            if let Some(v) = any.downcast_ref::<$t>() {
                return LazyKey::from(v.clone());
            }
        )*};
    }
    as_key!(String &'static str i8 i16 i32 i64 isize u8 u16 u32 u64 usize bool char);
    let mut path = vec![child_index];
    let mut at = parent.upgrade();
    while let Some(p) = at {
        path.push(p.child_index);
        at = p.parent.upgrade();
    }
    path.reverse();
    LazyKey::new(TreePath(path))
}

/// A tree of `T` made by `block` (Jewel's `buildTree`): `add_node(data) { … }` and `add_leaf(data)` in it.
///
/// Kotlin: `buildTree(builder: TreeGeneratorScope<T>.() -> Unit): Tree<T>`
pub fn build_tree<T: 'static>(block: impl FnOnce(&mut TreeBuilder<T>)) -> Tree<T> {
    let mut builder = TreeBuilder { elements: Vec::new(), parent: Weak::new(), depth: 0 };
    block(&mut builder);
    Tree { roots: Rc::new(builder.elements) }
}
