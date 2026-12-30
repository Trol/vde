use std::{collections::BTreeMap, error::Error as _, path::PathBuf};

use vde_config::{
    ADMINISTRATORS_FILE, Administrator, Offered, Permitted, Powers, Watch, WithoutEffect,
    without_effect,
};

const ROOT: u32 = 0;

#[derive(Debug)]
pub struct Rules {
    path: PathBuf,
    owner: u32,
    watch: Option<Watch>,
    warned: Vec<String>,
}

impl Rules {
    pub fn of_this_machine() -> Self {
        Self::at(PathBuf::from(ADMINISTRATORS_FILE), ROOT)
    }

    pub fn at(path: PathBuf, owner: u32) -> Self {
        let watch = Watch::over(path.clone())
            .inspect_err(|error| {
                tracing::warn!(
                    error = error as &dyn std::error::Error,
                    "changed rules of the administrator are used from the next session on"
                );
            })
            .ok();

        Self {
            path,
            owner,
            watch,
            warned: Vec::new(),
        }
    }

    pub const fn watch(&self) -> Option<&Watch> {
        self.watch.as_ref()
    }

    pub fn may_have_changed(&self) -> bool {
        match self.watch.as_ref().map(Watch::look) {
            Some(Ok(changed)) => changed,
            None => true,

            Some(Err(error)) => {
                tracing::warn!(
                    error = &error as &dyn std::error::Error,
                    "the rules of the administrator are read anew"
                );
                true
            }
        }
    }

    pub fn permit(&mut self, person: &BTreeMap<String, Offered>, powers: &Powers) -> Permitted {
        let administrator = Administrator::read_at(&self.path, self.owner);
        let warnings = self.warnings(person, &administrator);

        if warnings != self.warned {
            for warning in &warnings {
                tracing::warn!("{warning}");
            }

            self.warned = warnings;
        }

        Permitted {
            person: person.clone(),
            administrator,
            powers: powers.clone(),
        }
    }

    fn warnings(
        &self,
        person: &BTreeMap<String, Offered>,
        administrator: &Administrator,
    ) -> Vec<String> {
        let path = self.path.display();
        let said_in = |place: &str, rules: &BTreeMap<String, Offered>| -> Vec<String> {
            without_effect(rules)
                .map(|(interface, why)| {
                    let why = match why {
                        WithoutEffect::Unknown => "VDE offers nothing of that name",
                        WithoutEffect::Needed => "no program can do without it",
                    };

                    format!("{place} names {interface}, which has no effect: {why}")
                })
                .collect()
        };
        let mut warnings = said_in("the settings file", person);

        match administrator {
            Administrator::Silent => {}
            Administrator::Ruled(rules) => warnings.extend(said_in(&path.to_string(), rules)),

            Administrator::Unusable(unusable) => {
                let cause = unusable
                    .source()
                    .map_or_else(String::new, |source| format!(": {source}"));

                warnings.push(format!(
                    "every power is kept from all but VDE's own, as {unusable}{cause}"
                ));
            }
        }

        warnings
    }
}

#[cfg(test)]
mod tests;
