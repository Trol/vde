# How VDE speaks other languages

Every sentence a person reads in VDE lies in a catalogue and not in the code. English is the source, and Arabic, German and Polish are
translated from it. [DESIGN.md](DESIGN.md) says how the English sounds. The translations were made by a machine and wait for people who speak them.

## Where the words are

- `crates/<crate>/lang/<language>.ftl` holds the words of one crate in one language, written in [Fluent](https://projectfluent.org).
- `build.rs` calls `vde-words-build`, which turns the catalogues into one Rust function for each message. The crate reaches them as `crate::words`.
- `vde_words::common` holds the words several crates share: `not_now`, `cancel`, `copy`, `today`, `items` and the like. Look there first.
- `vde_words::settle` says which language is spoken: the one in `language` of the settings file, else the first that is known in `LANGUAGE`, then
  `LC_ALL`, `LC_MESSAGES` or `LANG`. A program calls `vde_config::speak()` first of all in `main`. A change in the settings is heard at once, and
  what is on the screen is drawn anew. Until then English is spoken, which is what the tests hear.

## Writing a message

```
not-now = Not now

deleted =
    { $count ->
        [one] { $name } deleted
       *[other] { $count } files deleted
    }
```

`words::not_now()` gives a `&'static str`, so it fits wherever a name written in the code did. `words::deleted(3, "a.txt")` gives a `String`.

- A name is kebab-case and says what the message is for: `share-password-wrong`, not `error-3`. It is no word of Rust.
- **Variables are taken in the order of the alphabet**, so that rewording a sentence never swaps them.
- A variable is a count when it is called `$count` or ends in `-count`. It takes any whole number, is written with its groups apart, and is the only
  kind to choose a plural by. A number that is no count, such as a year, a port or a size in pixels, has another name.
- Any other variable takes whatever can be shown. One that a message chooses by, such as `{ $kind -> [file] … *[folder] … }`, takes a `&str`.
- Functions, attributes and comments are refused, and so is a translation with a message or a variable that English does not have.
- **A sentence is one message.** It is never put together from pieces in the code, and no ending is added to a word: each language orders and bends its
  own. Two sentences that differ in one word are two messages, unless that word is a name.
- Keys are called as they stand on a keyboard of the language, `Strg` and `Entf` in German. `keycaps.rs` of `vde-widgets` names every key that is drawn or
  told, and sentences use the same names. The file of settings keeps the English ones.
- Text that begins or ends with a space is written `{ " " }`.

A table in the code names a message without saying it, so that it follows the language: `const SIZES: [(fn() -> &'static str, u32); 2] =
[(words::slim, 36), (words::large, 60)];`

## What is not translated

- What the machine reads: keys of settings, identifiers, names of D-Bus, commands, paths and MIME types. A text that is shown and also compared, kept or
  used to find something again is split into an identifier that stays and a message that is shown.
- What is written for whoever repairs VDE: logs, what a program prints on its standard error, `--help`, panics. An error that a surface shows is
  translated: its `#[error("{}", words::…)]` asks the catalogue.
- Names: VDE, programs, fonts, devices, protocols, languages of programming.
- Tests. They hear English, and hold that the words are what they were.

## Numbers, days and sizes

- `vde_words::numbers()` writes and reads numbers as `LC_NUMERIC` has it: `whole`, `decimal`, `shortest` and `read`. What a person types is read
  by `read`, never by `parse`. What a file or a program reads stays with `format!` and `parse`.
- `vde_words::sized` tells a size in bytes, and `vde-dates` days and times as `LC_TIME` has them.
- If a language is chosen in the settings and the system is in another, numbers and days follow the chosen one.

A share of a hundred is `{ $share }٪` in Arabic and `{ $share }%` in Polish, both without a space, and `{ $share } %` in German.

## The words we use

| English | Arabic | German | Polish |
| --- | --- | --- | --- |
| file, folder | ملف، مجلد | Datei, Ordner | plik, folder |
| window, screen | نافذة، شاشة | Fenster, Bildschirm | okno, ekran |
| desktop (one of several) | سطح مكتب | Arbeitsfläche | pulpit |
| taskbar | الشريط | Leiste | panel |
| start menu | قائمة البدء | Startmenü | menu start |
| settings | الإعدادات | Einstellungen | ustawienia |
| share (on a network) | مجلد مشترك | Freigabe | udział |
| drive | قرص | Laufwerk | dysk |
| bin | سلة المهملات | Papierkorb | kosz |
| clipboard | الحافظة | Zwischenablage | schowek |
| screenshot | لقطة شاشة | Bildschirmfoto | zrzut ekranu |
| shortcut (of keys) | اختصار | Tastenkürzel | skrót |
| password | كلمة المرور | Passwort | hasło |
| notification | إشعار | Benachrichtigung | powiadomienie |
| program | برنامج | Programm | program |
| sleep, hibernate (of a computer) | سكون، إسبات | Bereitschaft, Ruhezustand | uśpienie, hibernacja |
| touchpad | لوحة اللمس | Touchpad | touchpad |
| night light | الإضاءة الليلية | Nachtlicht | nocne światło |

German says "du" where it cannot do without, Polish and Arabic avoid the person or use the plain imperative. A button is an infinitive in German
("Speichern"), an imperative in Polish ("Zapisz") and a noun of action in Arabic ("حفظ"). Labels have one large letter at their start, as in English,
save for the nouns of German. Quotation marks are „…“ in German, „…” in Polish and «…» in Arabic. An ellipsis after a whole word has a space before it in German.

## From right to left

Arabic is laid out from right to left. A program is laid out as ever, and what `vde-toolkit` hands to the renderer is turned about the middle of the
window as the last step, as the pointer is as the first. So nothing in between knows of it. What has its own direction, such as a field, the text of an
editor or a picture, keeps it and only changes place.

- **An island** is what keeps its direction. A field, an editor, a canvas and code are drawn between `Sketch::island_within` and `island_to`: what is drawn there is
  moved with the island and not turned, and the pointer is moved back the same way. Every field of `vde-widgets` is one by itself.
- **A field begins where its text is read from**: the first letter in it decides, and where there is none, as in an empty one, a number or a hidden
  password, the language of VDE does (`begins_at_the_right`).
- **What one draws or drags in** (`Element::stroked`) is an island too: a map of the screens, a field of colours, the picture a part is cut from.
  What only shows where things really stand, as the card of the second screen does, makes one by itself.
- **What lies over islands** says so with `Sketch::mainland`, as dialogs, the palette and what floats over a canvas do. Otherwise the pointer is
  taken for one in the island beneath.
- **The compositor** turns the title bars it draws around other programs, and the names under windows seen from above, by itself (`Order`), as it knows nothing of
  the toolkit.
- **A drag stays on the ground it began on**, inside an island or outside, wherever it goes.
- **Left and Right change places** where they move among elements, with Shift and Control too. They do not where text is typed, on a canvas, or with Alt or Super.
- **An icon that points along the line of reading** has its opposite in `mirror::icon`. Signs of playing stay as they are.

## Another language

1. Add it to `Language` in `vde-words`, with the forms of its counts, and to `LANGUAGES` in `vde-words-build`.
2. Add `lang/<code>.ftl` to every crate that has a `lang`. `cargo nextest run -p xtask` says which messages are missing.
3. Add `Name[<code>]` and `Comment[<code>]` to the files in `packaging`.
