pub(crate) fn paired(possible: &[Vec<usize>]) -> Vec<Option<usize>> {
    let most = possible.iter().flatten().max().map_or(0, |most| most + 1);
    let mut taken_by = vec![None; most];

    for screen in 0..possible.len() {
        found_a_place(screen, possible, &mut taken_by, &mut vec![false; most]);
    }

    (0..possible.len())
        .map(|screen| taken_by.iter().position(|taker| *taker == Some(screen)))
        .collect()
}

fn found_a_place(
    screen: usize,
    possible: &[Vec<usize>],
    taken_by: &mut [Option<usize>],
    tried: &mut [bool],
) -> bool {
    for &place in &possible[screen] {
        if std::mem::replace(&mut tried[place], true) {
            continue;
        }

        if taken_by[place].is_none_or(|taker| found_a_place(taker, possible, taken_by, tried)) {
            taken_by[place] = Some(screen);
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::paired;

    #[test]
    fn a_screen_keeps_its_first_choice_where_nobody_needs_it_more() {
        assert_eq!(paired(&[vec![2, 0, 1], vec![0, 1, 2]]), [Some(2), Some(0)]);
    }

    #[test]
    fn a_screen_with_a_choice_gives_way_to_one_without() {
        assert_eq!(paired(&[vec![0, 1], vec![0]]), [Some(1), Some(0)]);
    }

    #[test]
    fn a_screen_too_many_goes_without_and_the_others_do_not() {
        assert_eq!(paired(&[vec![0], vec![0], vec![]]), [Some(0), None, None]);
        assert_eq!(paired(&[]), []);
    }
}
