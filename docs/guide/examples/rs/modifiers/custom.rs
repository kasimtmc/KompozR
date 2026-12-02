use kompoz::prelude::*;

// A modifier of your own is a method of Modifier (a trait of yours) that chains others.
pub trait NoteModifiers {
    fn outlined(self, color: Color) -> Modifier;
    fn unread_dot(self, unread: bool) -> Modifier;
}

impl NoteModifiers for Modifier {
    // (plain code takes every argument: a modifier's `_with` form is the one with all of them)
    fn outlined(self, color: Color) -> Modifier {
        self.border_with(1.dp(), color, RoundedCornerShape(8.dp())).padding(8.dp())
    }

    // draw_behind draws under the content, in the element's size.
    fn unread_dot(self, unread: bool) -> Modifier {
        self.draw_behind(move |scope| {
            if unread {
                let r = scope.to_px(4.dp());
                let center = Offset::new(scope.size().width - r, r);
                // (named arguments outside a composable: named_args!)
                named_args!(scope.draw_circle(Color::Red, radius = r, center = center));
            }
        })
    }
}

#[kompozable]
pub fn Note(text: String, unread: bool) {
    Text(text, modifier = Modifier.unread_dot(unread).outlined(Color::Gray));
}
