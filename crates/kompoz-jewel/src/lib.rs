//! A tree the user opens and closes, its rows composed as they come into view — files and folders, a document's
//! outline, settings in groups. Compose has none; this is JetBrains Jewel's (IntelliJ's Compose UI) lazy tree, the
//! C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! val tree = remember {
//!     buildTree {
//!         addNode("src") {
//!             addLeaf("main.cpp")
//!             addNode("ui") { addLeaf("list.cpp") }
//!         }
//!         addLeaf("README.md")
//!     }
//! }
//! val treeState = rememberTreeState()
//! LazyTree(tree = tree, treeState = treeState, onElementDoubleClick = { open(it.data) }) { element ->
//!     Text(element.data)
//! }
//! ```
//!
//! A node's block (its children) runs when it is first opened, so a big tree is built as it is looked at; an
//! element's id is its data unless given (`addNode(data, id = …)`), and the ids must differ. A row shows its
//! element's content after an arrow that opens and closes it (a double click does too), indented by its depth; a
//! click selects it (Ctrl adds or takes one away, Shift a range: [`SelectionMode`]). The tree takes the keyboard
//! focus as one: Up and Down move the selection (Shift extends it), Right opens a node or goes to its first child,
//! Left closes it or goes to its parent, Home and End, Enter is a double click, Ctrl+A selects all. To accessibility
//! services each row says whether it is selected and open, with actions that open and close it.

#![allow(non_snake_case, non_upper_case_globals)]

mod lazy_tree;
mod state;
mod tree;

pub use lazy_tree::{LazyTree, LazyTreeDefaults, SelectionMode};
pub use state::{TreeState, remember_tree_state};
pub use tree::{Tree, TreeBuilder, TreeElement, TreeElementData, build_tree};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        LazyTree, LazyTreeDefaults, SelectionMode, Tree, TreeBuilder, TreeElement, TreeState, build_tree,
        remember_tree_state,
    };
}
