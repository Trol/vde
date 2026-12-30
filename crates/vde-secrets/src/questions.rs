use vde_work::{Asked, Given, KeptSecret, WantsSecrets, WantsTheKeyring};

use crate::{
    error::NotAsked,
    host::{Asks, Wants},
};

pub struct Windows;

impl Asks for Windows {
    fn to_open(&self, program: &str, asked: &Asked) -> Result<(), NotAsked> {
        WantsTheKeyring {
            program: program.to_owned(),
        }
        .put(asked)
        .map_err(|source| NotAsked::NoWindow { source })
    }

    fn for_leave(&self, wants: &Wants, asked: &Asked) -> Result<Option<Given>, NotAsked> {
        WantsSecrets {
            program: wants.program.clone(),
            kept: wants
                .items
                .iter()
                .map(|item| KeptSecret {
                    label: item.label.clone(),
                    by: item.by.clone(),
                })
                .collect(),
        }
        .put(asked)
        .map_err(|source| NotAsked::NoWindow { source })
    }
}
