use kompoz::foundation::lazy::item_key;
use kompoz::prelude::*;

#[derive(Clone, PartialEq, Debug)]
pub struct Contact {
    pub id: i32,
    pub name: String,
}

#[kompozable]
pub fn ContactList(contacts: Vec<Contact>, on_open: impl Fn(&Contact) + 'static) {
    // Only the rows on screen are composed; the keys keep each row's state with its contact.
    LazyColumn(
        modifier = Modifier.fill_max_size(),
        content_padding = PaddingValues::hv(0.dp(), 8.dp()),
        content = move |this: &mut LazyListScope| {
            let count = contacts.len();
            this.item(content = move || Text(format!("{count} contacts"), modifier = Modifier.padding(16.dp())));
            let on_open = on_open.clone();
            this.items_list(
                contacts.clone(),
                key = item_key(|c: &Contact| c.id),
                item_content = move |contact: &Contact| {
                    let (open, contact) = (on_open.clone(), contact.clone());
                    Text(
                        contact.name.clone(),
                        modifier =
                            Modifier.fill_max_width().clickable(on_click = move || open(&contact)).padding(16.dp()),
                    );
                },
            );
        },
    );
}
