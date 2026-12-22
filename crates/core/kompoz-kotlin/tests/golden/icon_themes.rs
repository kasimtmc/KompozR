::kompoz::__kompoz_feature_icons_outlined!("Icons.Outlined.Search");
::kompoz::__kompoz_feature_icons_rounded!("Icons.Rounded.Home");
::kompoz::__kompoz_feature_icons_sharp!("Icons.Sharp.Menu");
::kompoz::__kompoz_feature_icons_twotone!("Icons.TwoTone.Star");
::kompoz::__kompoz_feature_icons_outlined!("Icons.AutoMirrored.Outlined.ArrowBack");
::kompoz::__kompoz_feature_icons!("Icons.Filled.Add");
::kompoz::__kompoz_feature_icons!("Icons.AutoMirrored.Filled.ArrowBack");
::kompoz::__kompoz_feature_icons_filled!("Icons.Filled.Alarm");
::kompoz::__kompoz_feature_icons_filled!("Icons.Default.Alarm");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn IconThemes(Search: impl ::core::convert::Into<::std::string::String>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let mut items = ::kompoz::runtime::kt::List(3, |it| it);
    Column(|| {
        VectorIcon(Icons::Outlined::Search(), ::core::option::Option::Some(Search.clone()));
        VectorIcon(Icons::Outlined::Search(), ::core::option::Option::None);
        VectorIcon(Icons::Rounded::Home(), ::core::option::Option::None);
        VectorIcon(Icons::Sharp::Menu(), ::core::option::Option::None);
        VectorIcon(Icons::TwoTone::Star(), ::core::option::Option::None);
        VectorIcon(Icons::AutoMirrored::Outlined::ArrowBack(), ::core::option::Option::None);
        VectorIcon(Icons::Filled::Add(), ::core::option::Option::None);
        VectorIcon(Icons::AutoMirrored::Filled::ArrowBack(), ::core::option::Option::None);
        VectorIcon(Icons::Filled::Alarm(), ::core::option::Option::None);
        VectorIcon(
            Icons::Default::Alarm(),
            ::core::option::Option::Some(::kompoz::runtime::kt::template!(::kompoz::runtime::kt::KtList::size(&items))),
        );
    });
}
