use serde_json::{Map, Value};
use vde_vault::Attributes;

use crate::error::{Error, Result};

#[derive(Debug, Default)]
pub struct Told(Map<String, Value>);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub attributes: Attributes,
    pub content: Option<String>,
}

impl Told {
    pub fn understood(json: &[u8]) -> Result<Self> {
        serde_json::from_slice(json)
            .map(Self)
            .map_err(|source| Error::AttributesNotUnderstood { source })
    }

    pub fn of(&self, folder: &str, key: &str) -> Known {
        let Some(told) = self.0.get(&format!("{folder}/{key}")) else {
            return Known::default();
        };

        Known {
            attributes: told
                .get("attributes")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
                .collect(),
            content: told
                .get("$fdo_mime_type")
                .and_then(Value::as_str)
                .filter(|content| !content.is_empty())
                .map(ToOwned::to_owned),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Known, Told};
    use crate::error::Error;

    #[test]
    fn an_entry_is_told_by_its_folder_and_its_name_even_with_a_stroke_in_it() {
        let told = Told::understood(
            br#"{
                "$fdo_created": "1700000000",
                "Secret Service/mail/ada": {
                    "$fdo_mime_type": "text/plain",
                    "attributes": { "user": "ada", "server": "example.org", "port": 993 }
                },
                "Odd/one": "text"
            }"#,
        )
        .unwrap();
        let known = told.of("Secret Service", "mail/ada");

        assert_eq!(known.content.as_deref(), Some("text/plain"));
        assert_eq!(known.attributes["user"], "ada");
        assert_eq!(known.attributes.len(), 2);
        assert_eq!(told.of("Odd", "one"), Known::default());
        assert_eq!(told.of("Odd", "two"), Known::default());
    }

    #[test]
    fn what_is_no_list_of_attributes_is_told_and_not_passed_over() {
        for json in [&b"[]"[..], b"", b"{\"a\":"] {
            assert!(matches!(
                Told::understood(json),
                Err(Error::AttributesNotUnderstood { .. })
            ));
        }
    }
}
