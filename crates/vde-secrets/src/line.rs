use aes::Aes128;
use cbc::{
    Decryptor, Encryptor,
    cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7},
};
use crypto_bigint::{
    Odd, U1024,
    modular::{FixedMontyForm, FixedMontyParams},
};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use vde_vault::Bytes;
use zeroize::Zeroizing;

const LONG: usize = 128;
const KEY: usize = 16;
const PRIME: U1024 = U1024::from_be_hex(
    "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74\
     020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F1437\
     4FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED\
     EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE65381FFFFFFFFFFFFFFFF",
);

#[derive(Clone, Default)]
pub enum Line {
    #[default]
    Plain,
    Sealed(Zeroizing<[u8; KEY]>),
}

impl Line {
    pub fn agreed(theirs: &[u8]) -> vde_vault::Result<Option<(Self, Vec<u8>)>> {
        let first = theirs.iter().position(|byte| *byte != 0).unwrap_or(0);
        let theirs = &theirs[first..];

        if theirs.is_empty() || theirs.len() > LONG {
            return Ok(None);
        }

        let mut padded = [0; LONG];

        padded[LONG - theirs.len()..].copy_from_slice(theirs);

        let theirs = U1024::from_be_slice(&padded);
        let is_sound = theirs > U1024::ONE && theirs < PRIME.wrapping_sub(&U1024::ONE);

        if !is_sound {
            return Ok(None);
        }

        let mut own = Zeroizing::new([0; LONG]);

        vde_vault::fill(own.as_mut_slice())?;

        let own = Zeroizing::new(U1024::from_be_slice(own.as_slice()));
        let (public, shared) = (raised(&U1024::from_u8(2), &own), raised(&theirs, &own));

        Ok(Some((
            Self::Sealed(made_from(&shared)),
            public.to_be_bytes().to_vec(),
        )))
    }

    pub fn sends(&self, value: &Bytes) -> vde_vault::Result<(Vec<u8>, Vec<u8>)> {
        let Self::Sealed(key) = self else {
            return Ok((Vec::new(), value.reveal().to_vec()));
        };
        let mut begins = [0; KEY];

        vde_vault::fill(&mut begins)?;

        let sealed = Encryptor::<Aes128>::new(&(**key).into(), &begins.into())
            .encrypt_padded_vec::<Pkcs7>(value.reveal());

        Ok((begins.to_vec(), sealed))
    }

    pub fn receives(&self, begins: &[u8], sent: &[u8]) -> Option<Bytes> {
        let Self::Sealed(key) = self else {
            return Some(Bytes::of(sent));
        };
        let begins: [u8; KEY] = begins.try_into().ok()?;

        Decryptor::<Aes128>::new(&(**key).into(), &begins.into())
            .decrypt_padded_vec::<Pkcs7>(sent)
            .ok()
            .map(Bytes::owned)
    }
}

fn raised(base: &U1024, by: &U1024) -> U1024 {
    let prime = FixedMontyParams::new(Odd::new(PRIME).expect("the prime is odd"));

    FixedMontyForm::new(base, &prime).pow(by).retrieve()
}

fn made_from(shared: &U1024) -> Zeroizing<[u8; KEY]> {
    let hashed = |key: &[u8], of: &[u8]| {
        let mut hashed = Hmac::<Sha256>::new_from_slice(key).expect("any length is taken");

        hashed.update(of);
        Zeroizing::new(<[u8; 32]>::from(hashed.finalize().into_bytes()))
    };
    let shared = Zeroizing::new(shared.to_be_bytes().to_vec());
    let drawn = hashed(&[0; 32], &shared);
    let made = hashed(drawn.as_slice(), &[1]);
    let mut key = Zeroizing::new([0; KEY]);

    key.copy_from_slice(&made[..KEY]);
    key
}

#[cfg(test)]
mod tests {
    use crypto_bigint::U1024;
    use vde_vault::Bytes;

    use super::{Line, PRIME, made_from, raised};

    #[test]
    fn both_ends_agree_on_a_key_that_was_never_sent() {
        let own = U1024::from_u64(0xdead_beef_1234_5678);
        let public = raised(&U1024::from_u8(2), &own);
        let (line, theirs) = Line::agreed(&public.to_be_bytes()).unwrap().unwrap();
        let shared = raised(&U1024::from_be_slice(&theirs), &own);
        let other_end = Line::Sealed(made_from(&shared));

        for value in [&b""[..], b"hunter2", &[7; 16], &[9; 1000]] {
            let (begins, sent) = line.sends(&Bytes::of(value)).unwrap();

            assert_ne!(sent, value);
            assert_eq!(other_end.receives(&begins, &sent).unwrap().reveal(), value);
        }

        assert!(line.receives(&[0; 3], b"x").is_none());
        assert!(line.receives(&[0; 16], b"no whole block").is_none());
    }

    #[test]
    fn numbers_that_would_give_the_key_away_are_refused() {
        let below = PRIME.wrapping_sub(&U1024::ONE).to_be_bytes();

        for weak in [
            &[][..],
            &[0],
            &[1],
            &[0, 0, 1],
            &below,
            &PRIME.to_be_bytes(),
            &[255; 129],
        ] {
            assert!(Line::agreed(weak).unwrap().is_none());
        }
    }

    #[test]
    fn a_plain_line_sends_what_it_is_given() {
        let (begins, sent) = Line::Plain.sends(&Bytes::of(b"open")).unwrap();

        assert_eq!(
            (begins.as_slice(), sent.as_slice()),
            (&b""[..], &b"open"[..])
        );
        assert_eq!(
            Line::Plain.receives(b"", b"open").unwrap().reveal(),
            b"open"
        );
    }
}
