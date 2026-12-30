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

#[cfg(test)]
mod tests {
    use super::{Belongs, stacks};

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
}
