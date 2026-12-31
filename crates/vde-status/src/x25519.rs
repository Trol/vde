use crypto_bigint::{
    Choice, CtSelect, Odd, U256,
    modular::{FixedMontyForm, FixedMontyParams},
};
use zeroize::Zeroizing;

pub(crate) const LONG: usize = 32;

type Element = FixedMontyForm<{ U256::LIMBS }>;

pub(crate) fn public_key(private: &[u8; LONG]) -> [u8; LONG] {
    const BASE: [u8; LONG] = {
        let mut base = [0; LONG];

        base[0] = 9;
        base
    };

    multiplied(private, &BASE)
}

pub(crate) fn clamped(private: &[u8; LONG]) -> Zeroizing<[u8; LONG]> {
    let mut clamped = Zeroizing::new(*private);

    clamped[0] &= 248;
    clamped[LONG - 1] &= 127;
    clamped[LONG - 1] |= 64;
    clamped
}

fn multiplied(scalar: &[u8; LONG], point: &[u8; LONG]) -> [u8; LONG] {
    const PRIME: Odd<U256> = Odd::<U256>::from_be_hex(
        "7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffed",
    );
    const BITS: usize = 255;

    let field = FixedMontyParams::new(PRIME);
    let scalar = clamped(scalar);
    let mut point = *point;

    point[LONG - 1] &= 127;

    let point = U256::from_le_slice(&point);
    let point = if point >= PRIME.get() {
        point.wrapping_sub(&PRIME.get())
    } else {
        point
    };

    let start = Element::new(&point, &field);
    let a24 = Element::new(&U256::from_u32(121_665), &field);
    let (mut x2, mut z2) = (Element::one(&field), Element::zero(&field));
    let (mut x3, mut z3) = (start, Element::one(&field));
    let mut is_swapped = 0;

    for at in (0..BITS).rev() {
        let bit = (scalar[at / 8] >> (at % 8)) & 1;

        swap(&mut x2, &mut x3, is_swapped ^ bit);
        swap(&mut z2, &mut z3, is_swapped ^ bit);
        is_swapped = bit;

        let (a, b) = (x2.add(&z2), x2.sub(&z2));

        let (aa, bb) = (a.square(), b.square());

        let e = aa.sub(&bb);
        let (da, cb) = (x3.sub(&z3).mul(&a), x3.add(&z3).mul(&b));

        x3 = da.add(&cb).square();
        z3 = start.mul(&da.sub(&cb).square());
        x2 = aa.mul(&bb);
        z2 = e.mul(&aa.add(&a24.mul(&e)));
    }

    swap(&mut x2, &mut x3, is_swapped);
    swap(&mut z2, &mut z3, is_swapped);

    let inverse = z2.pow(&PRIME.get().wrapping_sub(&U256::from_u8(2)));
    let mut bytes = [0; LONG];

    bytes.copy_from_slice(x2.mul(&inverse).retrieve().to_le_bytes().as_ref());
    bytes
}

fn swap(one: &mut Element, other: &mut Element, by: u8) {
    one.as_montgomery_mut()
        .ct_swap(other.as_montgomery_mut(), Choice::from_u8_lsb(by));
}

#[cfg(test)]
mod tests {
    use super::{LONG, multiplied, public_key};

    fn bytes(hex: &str) -> [u8; LONG] {
        std::array::from_fn(|at| u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).unwrap())
    }

    #[test]
    fn the_public_keys_of_rfc_7748_are_made() {
        for (private, public) in [
            (
                "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
                "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a",
            ),
            (
                "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
                "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f",
            ),
        ] {
            assert_eq!(public_key(&bytes(private)), bytes(public));
        }
    }

    #[test]
    fn the_rounds_of_rfc_7748_come_out_as_they_are_written() {
        let mut key = bytes("0900000000000000000000000000000000000000000000000000000000000000");

        let mut point = key;

        for round in 1..=1000 {
            let made = multiplied(&key, &point);

            point = key;
            key = made;

            if round == 1 {
                assert_eq!(
                    key,
                    bytes("422c8e7a6227d7bca1350b3e2bb7279f7897b87bb6854b783c60e80311ae3079")
                );
            }
        }

        assert_eq!(
            key,
            bytes("684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51")
        );
    }
}
