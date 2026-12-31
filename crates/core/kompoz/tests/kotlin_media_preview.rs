//! (stage 20) A multitrack edit previewed in Kotlin's syntax (kr/media_preview.kr): a composition player built for a
//! weak device, its composition set (the composition it holds), scrubbing on and off — over a host-less dispatcher
//! (the composition never opened: what Kotlin's calls make of the player is what is looked at).

#![allow(non_snake_case, non_upper_case_globals, dead_code, unused_variables)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kr/media_preview.kr");

fn the_player_is_built_and_driven_as_written() {
    let dispatcher = kompoz::coroutines::Dispatcher::new();
    dispatcher.make_main();
    let player = weak_device_player();
    assert!(player.composition().is_none());
    edit(player.clone(), 0.2);
    let c = player.composition().expect("its composition");
    assert_eq!(c.sequences.len(), 1);
    assert_eq!(c.sequences[0].edited_media_items[0].effects.video_effects.len(), 1);
    scrub(player.clone(), 1_200, false);
    assert!(player.is_scrubbing_mode_enabled());
    scrub(player.clone(), 1_200, true);
    assert!(!player.is_scrubbing_mode_enabled());
    player.release();
    dispatcher.run_ready();
}

tests!(the_player_is_built_and_driven_as_written);
