use crate::drawn::Step;

pub fn file_of(steps: &[Step]) -> Vec<u8> {
    const MAGIC: &[u8; 4] = b"Xcur";
    const HEAD: u32 = 16;
    const VERSION: u32 = 0x1_0000;
    const IMAGE: u32 = 0xfffd_0002;
    const VERSION_OF_AN_IMAGE: u32 = 1;
    const HEAD_OF_AN_IMAGE: u32 = 36;
    const LINE_OF_THE_LIST: u32 = 12;

    let count = steps.len() as u32;

    let mut file = MAGIC.to_vec();
    let mut at = HEAD + LINE_OF_THE_LIST * count;

    put(&mut file, &[HEAD, VERSION, count]);

    for step in steps {
        put(&mut file, &[IMAGE, step.size, at]);
        at += HEAD_OF_AN_IMAGE + step.pixels.bytes.len() as u32;
    }

    for step in steps {
        let head = [
            HEAD_OF_AN_IMAGE,
            IMAGE,
            step.size,
            VERSION_OF_AN_IMAGE,
            step.pixels.size.width as u32,
            step.pixels.size.height as u32,
            step.tip.0,
            step.tip.1,
            step.lasts,
        ];

        put(&mut file, &head);
        file.extend(&step.pixels.bytes);
    }

    file
}

fn put(file: &mut Vec<u8>, numbers: &[u32]) {
    for number in numbers {
        file.extend(number.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use xcursor::parser::parse_xcursor;

    use super::file_of;
    use crate::faces::FACES;

    #[test]
    fn a_file_is_read_by_others_as_it_was_drawn() {
        let arrow = &FACES[0];
        let steps = arrow.steps().unwrap();
        let read = parse_xcursor(&file_of(&steps)).unwrap();

        assert_eq!(read.len(), steps.len());

        for (read, step) in read.iter().zip(&steps) {
            assert_eq!((read.size, read.delay), (step.size, step.lasts));
            assert_eq!((read.xhot, read.yhot), step.tip);
            assert_eq!(read.width, step.pixels.size.width as u32);
        }

        assert_eq!(read[0].pixels_rgba, steps[0].pixels.bytes);
    }
}
