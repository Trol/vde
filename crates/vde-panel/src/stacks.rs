pub trait Belongs {
    fn program(&self) -> &str;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack<W> {
    pub program: String,
    pub windows: Vec<W>,
    pub is_pinned: bool,
}

pub fn stacks<W: Belongs + Clone>(
    open: &[W],
    pinned: &[String],
    is_stacked: bool,
    id_of: impl Fn(&str) -> String,
) -> Vec<Stack<W>> {
    let mut stacks: Vec<Stack<W>> = Vec::new();

    for program in pinned {
        if stacks.iter().all(|stack| stack.program != *program) {
            stacks.push(Stack {
                program: program.clone(),
                windows: Vec::new(),
                is_pinned: true,
            });
        }
    }

    for window in open {
        let program = id_of(window.program());
        let last = stacks
            .iter()
            .rposition(|stack| !program.is_empty() && stack.program == program);
        let is_joined = last.is_some_and(|at| is_stacked || stacks[at].windows.is_empty());

        match last {
            Some(at) if is_joined => stacks[at].windows.push(window.clone()),

            _ => {
                let stack = Stack {
                    is_pinned: last.is_some_and(|at| stacks[at].is_pinned),
                    program,
                    windows: vec![window.clone()],
                };

                stacks.insert(last.map_or(stacks.len(), |at| at + 1), stack);
            }
        }
    }

    stacks
}

pub fn with_any<W>(
    stacks: Vec<Stack<W>>,
    name_of: impl Fn(&W) -> &str,
    known: &[String],
) -> Option<Stack<W>> {
    stacks.into_iter().find(|stack| {
        stack
            .windows
            .iter()
            .any(|window| known.iter().any(|name| name == name_of(window)))
    })
}

pub fn put_in_order<W>(stacks: &mut [Stack<W>], order: &[String]) {
    stacks.sort_by_key(|stack| {
        order
            .iter()
            .position(|program| *program == stack.program)
            .unwrap_or(order.len())
    });
}

pub fn shuffled<W>(stacks: &[Stack<W>], program: &str, nth: usize, place: usize) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut before = 0;
    let held = stacks
        .iter()
        .enumerate()
        .filter(|(_, stack)| stack.program == program)
        .nth(nth)
        .map(|(at, _)| at);
    let others = stacks
        .iter()
        .enumerate()
        .filter(|(at, _)| Some(*at) != held)
        .map(|(_, stack)| stack)
        .enumerate();

    for (at, stack) in others {
        let is_known = stack.program == program || order.contains(&stack.program);

        if stack.program.is_empty() || is_known {
            continue;
        }

        order.push(stack.program.clone());

        if at < place {
            before = order.len();
        }
    }

    order.insert(before, program.to_owned());
    order
}

#[cfg(test)]
mod tests {
    use super::{Belongs, put_in_order, shuffled, stacks, with_any};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Window(&'static str, u8);

    impl Belongs for Window {
        fn program(&self) -> &str {
            self.0
        }
    }

    const OPEN: [Window; 5] = [
        Window("notes", 1),
        Window("web", 2),
        Window("notes", 3),
        Window("", 4),
        Window("", 5),
    ];

    fn told(pinned: &[&str], is_stacked: bool) -> Vec<(String, Vec<u8>, bool)> {
        let pinned: Vec<String> = pinned.iter().map(|program| (*program).to_owned()).collect();

        stacks(&OPEN, &pinned, is_stacked, str::to_owned)
            .into_iter()
            .map(|stack| {
                let windows = stack.windows.iter().map(|window| window.1).collect();

                (stack.program, windows, stack.is_pinned)
            })
            .collect()
    }

    fn of(program: &str, windows: &[u8], is_pinned: bool) -> (String, Vec<u8>, bool) {
        (program.to_owned(), windows.to_vec(), is_pinned)
    }

    #[test]
    fn the_stack_that_holds_one_of_the_windows_that_were_shown_is_found() {
        let found = |known: &[&str]| {
            let known: Vec<String> = known.iter().map(|name| (*name).to_owned()).collect();
            let open = [("notes", "one"), ("web", "two"), ("notes", "three")];
            let stacks = stacks(
                &open.map(|(program, name)| Window(program, name.len() as u8)),
                &[],
                true,
                str::to_owned,
            );

            with_any(
                stacks,
                |window| if window.1 == 5 { "long" } else { "short" },
                &known,
            )
            .map(|stack| stack.program)
        };

        assert_eq!(found(&["long"]), Some("notes".to_owned()));
        assert_eq!(found(&["gone"]), None);
    }

    #[test]
    fn windows_of_one_program_are_stacked_and_those_of_none_never_are() {
        assert_eq!(
            told(&[], true),
            [
                of("notes", &[1, 3], false),
                of("web", &[2], false),
                of("", &[4], false),
                of("", &[5], false),
            ]
        );
    }

    #[test]
    fn windows_that_are_not_stacked_stand_beside_those_of_their_program() {
        assert_eq!(
            told(&[], false),
            [
                of("notes", &[1], false),
                of("notes", &[3], false),
                of("web", &[2], false),
                of("", &[4], false),
                of("", &[5], false),
            ]
        );
    }

    #[test]
    fn pinned_programs_come_first_and_hold_their_windows() {
        assert_eq!(
            told(&["mail", "web", "mail"], true)[..3],
            [
                of("mail", &[], true),
                of("web", &[2], true),
                of("notes", &[1, 3], false),
            ]
        );
        assert_eq!(
            told(&["notes"], false)[..2],
            [of("notes", &[1], true), of("notes", &[3], true)]
        );
    }

    #[test]
    fn what_is_shuffled_keeps_its_place_and_what_comes_later_stands_at_the_end() {
        let pinned = ["mail".to_owned(), "web".to_owned()];
        let mut stacks = stacks(&OPEN, &pinned, true, str::to_owned);

        let order = shuffled(&stacks, "mail", 0, 2);

        assert_eq!(order, ["web", "notes", "mail"]);

        put_in_order(&mut stacks, &order);

        let programs: Vec<&str> = stacks.iter().map(|stack| stack.program.as_str()).collect();

        assert_eq!(programs, ["web", "notes", "mail", "", ""]);
        assert_eq!(shuffled(&stacks, "mail", 0, 0), ["mail", "web", "notes"]);
        assert_eq!(shuffled(&stacks, "web", 0, 9), ["notes", "mail", "web"]);
    }

    #[test]
    fn windows_that_are_not_stacked_go_with_the_one_that_is_shuffled() {
        let mut stacks = stacks(&OPEN, &[], false, str::to_owned);

        let order = shuffled(&stacks, "notes", 1, 2);

        assert_eq!(order, ["web", "notes"]);

        put_in_order(&mut stacks, &order);

        assert_eq!(shuffled(&stacks, "notes", 1, 2), order);
        assert_eq!(shuffled(&stacks, "notes", 0, 1), order);
    }
}
