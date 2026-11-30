//! Lists and grids the user reorders by dragging their items. Compose has none; this is the API of the library
//! Compose apps use for it, Calvin-LL's Reorderable (sh.calvin.reorderable) — the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! val songs = remember { mutableStateListOf("Bir", "İki", "Üç") }
//! val listState = rememberLazyListState()
//! val reorderState = rememberReorderableLazyListState(listState) { from, to ->
//!     songs.add(to.index, songs.removeAt(from.index))
//! }
//! LazyColumn(state = listState) {
//!     items(songs, key = { it }) { song ->
//!         ReorderableItem(reorderState, key = song) { isDragging ->
//!             Row {
//!                 Text(song, modifier = Modifier.weight(1f))
//!                 Icon(Icons.Default.DragHandle, "Sırala", modifier = Modifier.draggableHandle())
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! The dragged item follows the finger (over the others: drawn above them), and each time it passes over another
//! reorderable item `on_move(from, to)` is called with the two items as the list last showed them: move yours there,
//! and the others glide to their new places (`animate_item`). Dragged near an end of the list, the list scrolls
//! (`scroll_threshold`, past `scroll_threshold_padding`); let go, the item settles into its place. Lazy grids and
//! staggered grids the same, their cells moving across lines and lanes.
//!
//! `Modifier.draggable_handle()` starts a drag where it is pressed and moved (the whole item, if put there);
//! `Modifier.long_press_draggable_handle()` after a long press, so that the list still scrolls under a finger. Only a
//! `ReorderableItem`'s content has them.
//!
//! For a short list that isn't lazy, [`ReorderableColumn`] and [`ReorderableRow`] lay their items out as a Column or
//! a Row; the order changes on the screen while dragging and `on_settle(from_index, to_index)` gets the move once the
//! item is let go. For accessibility services (and the keyboard), give the items custom actions that move them.

#![allow(non_snake_case, non_upper_case_globals)]

mod collection;
mod handle;
mod linear;

pub use collection::{
    ReorderableItem, ReorderableLazyCollectionDefaults, ReorderableLazyCollectionState, ReorderableLazyGridState,
    ReorderableLazyListState, ReorderableLazyStaggeredGridState, remember_reorderable_lazy_grid_state,
    remember_reorderable_lazy_list_state, remember_reorderable_lazy_staggered_grid_state,
};
pub use handle::{DragGestureDetector, ReorderableHandleModifiers};
pub use linear::{ReorderableColumn, ReorderableLinearItem, ReorderableRow};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        DragGestureDetector, ReorderableColumn, ReorderableHandleModifiers, ReorderableItem,
        ReorderableLazyCollectionDefaults, ReorderableLazyCollectionState, ReorderableLazyGridState,
        ReorderableLazyListState, ReorderableLazyStaggeredGridState, ReorderableLinearItem, ReorderableRow,
        remember_reorderable_lazy_grid_state, remember_reorderable_lazy_list_state,
        remember_reorderable_lazy_staggered_grid_state,
    };
}
