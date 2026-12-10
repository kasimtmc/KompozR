use kompoz::prelude::*;
use std::rc::Rc;

// The basket's target: it takes text — from the fruits, or dropped from another app.
struct Basket(MutableState<Vec<String>>);

impl DragAndDropTarget for Basket {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        let data = event.drag_data();
        if !matches!(data, DragData::Text { .. }) {
            return false;
        }
        self.0.update(|basket| basket.push(data.read_text()));
        true
    }
}

// Fruits dragged into a basket: each fruit a source carrying its name as text.
#[kompozable]
pub fn FruitBasket() {
    let mut basket = remember(mutable_state_of(Vec::<String>::new()));
    // (the target keeps the state itself: `state!(basket)`, the handle)
    let target: Rc<dyn DragAndDropTarget> = remember(Rc::new(Basket(state!(basket))));
    Column(
        vertical_arrangement = Arrangement::spaced_by(16.dp()),
        content = {
            Row(
                horizontal_arrangement = Arrangement::spaced_by(8.dp()),
                content = {
                    for fruit in ["Apple", "Pear"] {
                        let carried = move |_| {
                            Some(DragAndDropTransferData {
                                clip_entry: ClipEntry::with_plain_text(fruit),
                                ..Default::default()
                            })
                        };
                        Text(fruit, modifier = Modifier.drag_and_drop_source(carried).padding(8.dp()));
                    }
                },
            );
            Box(
                modifier = Modifier
                    .fill_max_width()
                    .height(120.dp())
                    .drag_and_drop_target(|event| event.has_mime_type("text/plain"), target.clone()),
                content = { Text(format!("Basket: {}", basket.join(", "))) },
            );
        },
    );
}
