use vde_core::Rect;

use super::{Consumer, Joined, SILENT_BGRX, WANTS_A_HEADER, WANTS_DAMAGE, a_film_told_of_damage};

fn has_finished(joined: &mut Joined) {
    joined.until("who looks to be done", |joined| {
        joined.consumer.handed();
        joined.source.can_show().unwrap()
    });
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn nothing_can_be_shown_while_who_looks_is_at_the_last_one() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER]);

    joined.shows();
    has_finished(&mut joined);
    joined.shows_at_once();

    for _ in 0..20 {
        joined.waits();
        joined.hears();

        assert!(!joined.source.can_show().unwrap());
    }

    has_finished(&mut joined);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn what_changed_while_who_looks_was_at_the_last_one_is_told_with_the_next() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER, WANTS_DAMAGE]);
    let (one, two) = (Rect::new(1, 1, 2, 2), Rect::new(10, 10, 4, 4));

    joined.damage_of_what_is_shown();
    has_finished(&mut joined);
    joined.shows_at_once();

    for change in [one, two] {
        joined.source.changed(&[change]);
        joined.waits();
        joined.hears();

        assert!(!joined.source.can_show().unwrap());
    }

    has_finished(&mut joined);

    assert_eq!(joined.damage_of_what_is_shown(), [one, two]);
}

#[test]
#[ignore = "needs a PipeWire daemon"]
fn one_that_left_while_at_a_picture_is_not_waited_for_by_who_stays() {
    let mut joined = a_film_told_of_damage(&[SILENT_BGRX], &[WANTS_A_HEADER]);

    let mut stays = Consumer::greeted(joined._daemon.reached(), vec![SILENT_BGRX]);
    let joins = joined.joins;

    joined.until("another to be there", |joined| {
        stays.look();

        joined
            .source_node
            .is_some_and(|node| stays.finds_both_ends(node))
    });
    stays.is_linked_to(joined.source_node.unwrap());
    joined.until("the other to join", |joined| {
        stays.look();
        joined.joins > joins && stays.has_pictures()
    });
    joined.until("both to be done", |joined| {
        joined.consumer.handed();
        stays.handed();
        joined.source.can_show().unwrap()
    });
    joined.shows_at_once();

    for _ in 0..20 {
        joined.waits();
        joined.hears();
        stays.look();
        stays.handed();
    }

    assert!(!joined.source.can_show().unwrap());

    drop(std::mem::replace(&mut joined.consumer, stays));

    joined.until("the one that left to be gone", |joined| {
        joined.consumer.handed();
        joined.source.can_show().unwrap()
    });
}
