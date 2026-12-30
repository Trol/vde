use vde_document::Manners;

use crate::words;

const BRACKETS: &[char] = &['{', '(', '['];
const BRACKETS_AND_COLON: &[char] = &['{', '(', '[', ':'];

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Language {
    #[default]
    Plain,
    Assembly,
    C,
    CSharp,
    Cpp,
    CMake,
    Css,
    Diff,
    Dockerfile,
    Fish,
    Glsl,
    Go,
    Haskell,
    Hlsl,
    Html,
    Ini,
    Java,
    JavaScript,
    Json,
    Kotlin,
    Lua,
    Makefile,
    Markdown,
    Nix,
    Perl,
    Php,
    PowerShell,
    Python,
    Ruby,
    Rust,
    Scss,
    Shell,
    Slang,
    Sql,
    Swift,
    Toml,
    TypeScript,
    Wgsl,
    Xml,
    Yaml,
    Zig,
}

impl Language {
    pub const ALL: [Self; 40] = [
        Self::Assembly,
        Self::C,
        Self::CSharp,
        Self::Cpp,
        Self::CMake,
        Self::Css,
        Self::Diff,
        Self::Dockerfile,
        Self::Fish,
        Self::Glsl,
        Self::Go,
        Self::Haskell,
        Self::Hlsl,
        Self::Html,
        Self::Ini,
        Self::Java,
        Self::JavaScript,
        Self::Json,
        Self::Kotlin,
        Self::Lua,
        Self::Makefile,
        Self::Markdown,
        Self::Nix,
        Self::Perl,
        Self::Php,
        Self::PowerShell,
        Self::Python,
        Self::Ruby,
        Self::Rust,
        Self::Scss,
        Self::Shell,
        Self::Slang,
        Self::Sql,
        Self::Swift,
        Self::Toml,
        Self::TypeScript,
        Self::Wgsl,
        Self::Xml,
        Self::Yaml,
        Self::Zig,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "Plain text",
            Self::Assembly => "Assembly",
            Self::C => "C",
            Self::CSharp => "C#",
            Self::Cpp => "C++",
            Self::CMake => "CMake",
            Self::Css => "CSS",
            Self::Diff => "Diff",
            Self::Dockerfile => "Dockerfile",
            Self::Fish => "Fish",
            Self::Glsl => "GLSL",
            Self::Go => "Go",
            Self::Haskell => "Haskell",
            Self::Hlsl => "HLSL",
            Self::Html => "HTML",
            Self::Ini => "INI",
            Self::Java => "Java",
            Self::JavaScript => "JavaScript",
            Self::Json => "JSON",
            Self::Kotlin => "Kotlin",
            Self::Lua => "Lua",
            Self::Makefile => "Makefile",
            Self::Markdown => "Markdown",
            Self::Nix => "Nix",
            Self::Perl => "Perl",
            Self::Php => "PHP",
            Self::PowerShell => "PowerShell",
            Self::Python => "Python",
            Self::Ruby => "Ruby",
            Self::Rust => "Rust",
            Self::Scss => "SCSS",
            Self::Shell => "Shell",
            Self::Slang => "Slang",
            Self::Sql => "SQL",
            Self::Swift => "Swift",
            Self::Toml => "TOML",
            Self::TypeScript => "TypeScript",
            Self::Wgsl => "WGSL",
            Self::Xml => "XML",
            Self::Yaml => "YAML",
            Self::Zig => "Zig",
        }
    }

    pub fn shown(self) -> &'static str {
        match self {
            Self::Plain => words::plain_text(),
            other => other.name(),
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        std::iter::once(Self::Plain)
            .chain(Self::ALL)
            .find(|language| language.name().eq_ignore_ascii_case(name))
    }

    fn of_a_short_name(name: &str) -> Option<Self> {
        Some(match name {
            "asm" | "s" | "nasm" | "x86asm" => Self::Assembly,
            "c" | "h" => Self::C,
            "cs" | "csx" | "csharp" => Self::CSharp,
            "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" | "inl" | "ipp" | "tpp"
            | "cppm" | "ixx" | "ino" => Self::Cpp,
            "cmake" => Self::CMake,
            "css" => Self::Css,
            "diff" | "patch" | "rej" => Self::Diff,
            "dockerfile" | "containerfile" => Self::Dockerfile,
            "fish" => Self::Fish,
            "glsl" | "vert" | "frag" | "comp" | "geom" | "tesc" | "tese" | "rgen" | "rchit"
            | "rmiss" => Self::Glsl,
            "go" | "golang" => Self::Go,
            "hs" | "haskell" => Self::Haskell,
            "hlsl" | "fx" | "fxh" | "hlsli" => Self::Hlsl,
            "html" | "htm" | "xhtml" | "vue" | "svelte" => Self::Html,
            "ini" | "conf" | "cfg" | "cnf" | "desktop" | "directory" | "service" | "socket"
            | "timer" | "mount" | "automount" | "target" | "path" | "slice" | "scope" | "swap"
            | "device" | "network" | "netdev" | "link" | "nspawn" | "nmconnection"
            | "properties" | "theme" | "hook" | "repo" | "prefs" => Self::Ini,
            "java" => Self::Java,
            "js" | "mjs" | "cjs" | "jsx" | "javascript" => Self::JavaScript,
            "json" | "jsonc" | "json5" | "geojson" | "webmanifest" | "ipynb" => Self::Json,
            "kt" | "kts" | "kotlin" => Self::Kotlin,
            "lua" => Self::Lua,
            "mk" | "mak" | "make" | "makefile" => Self::Makefile,
            "md" | "markdown" | "mkd" | "mdx" => Self::Markdown,
            "nix" => Self::Nix,
            "pl" | "pm" | "pod" | "perl" => Self::Perl,
            "php" | "phtml" => Self::Php,
            "ps1" | "psm1" | "psd1" | "powershell" | "pwsh" => Self::PowerShell,
            "py" | "pyw" | "pyi" | "python" => Self::Python,
            "rb" | "rake" | "gemspec" | "ru" | "ruby" => Self::Ruby,
            "rs" | "rust" => Self::Rust,
            "scss" | "sass" | "less" => Self::Scss,

            "sh" | "bash" | "zsh" | "ksh" | "ash" | "dash" | "shell" | "ebuild" | "install" => {
                Self::Shell
            }

            "slang" => Self::Slang,
            "sql" => Self::Sql,
            "swift" => Self::Swift,
            "toml" => Self::Toml,
            "ts" | "mts" | "cts" | "tsx" | "typescript" => Self::TypeScript,
            "wgsl" => Self::Wgsl,
            "xml" | "svg" | "xsl" | "xslt" | "xsd" | "rss" | "atom" | "plist" | "ui" | "qrc"
            | "csproj" | "vcxproj" | "xaml" | "policy" => Self::Xml,
            "yaml" | "yml" => Self::Yaml,
            "zig" | "zon" => Self::Zig,
            _ => return None,
        })
    }

    fn of_a_whole_name(name: &str) -> Option<Self> {
        Some(match name {
            "Makefile" | "makefile" | "GNUmakefile" | "Kbuild" => Self::Makefile,
            "Dockerfile" | "Containerfile" => Self::Dockerfile,
            "CMakeLists.txt" => Self::CMake,
            ".bashrc" | ".bash_profile" | ".bash_login" | ".bash_logout" | ".bash_aliases"
            | ".profile" | ".zshrc" | ".zshenv" | ".zprofile" | ".zlogin" | ".zlogout"
            | ".kshrc" | ".xinitrc" | ".xprofile" | ".envrc" | ".env" | "PKGBUILD" | "APKBUILD"
            | "bashrc" | "profile" | "zshrc" => Self::Shell,
            ".gitconfig" | ".gitmodules" | ".editorconfig" | ".npmrc" | ".wgetrc" | "gitconfig"
            | "mimeapps.list" => Self::Ini,
            "Cargo.lock" | "poetry.lock" | "uv.lock" => Self::Toml,
            "flake.lock" | "composer.lock" | "Pipfile.lock" => Self::Json,
            ".clang-format" | ".clang-tidy" | ".clangd" => Self::Yaml,
            "Rakefile" | "Gemfile" | "Vagrantfile" | "Brewfile" => Self::Ruby,
            _ => return None,
        })
    }

    fn of_a_file_name(name: &str) -> Option<Self> {
        if let Some(found) = Self::of_a_whole_name(name) {
            return Some(found);
        }

        if name.starts_with("Dockerfile.") || name.starts_with("Containerfile.") {
            return Some(Self::Dockerfile);
        }

        if name.starts_with("Makefile.") {
            return Some(Self::Makefile);
        }

        let (stem, ending) = name.rsplit_once('.')?;

        if stem.is_empty() {
            return None;
        }

        Self::of_a_short_name(&ending.to_ascii_lowercase())
    }

    fn of_a_first_line(line: &str) -> Option<Self> {
        if let Some(said) = line.strip_prefix("#!") {
            let mut words = said.split_whitespace();

            let mut program = words.next()?.rsplit('/').next()?;

            if program == "env" {
                program = words.find(|word| !word.starts_with('-') && !word.contains('='))?;
            }

            let program =
                program.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '.');

            return match program {
                "node" | "nodejs" | "deno" | "bun" => Some(Self::JavaScript),
                "make" => Some(Self::Makefile),
                program => Self::of_a_short_name(program),
            };
        }

        let line = line.trim_start_matches('\u{feff}').trim_start();
        let begins = |what: &str| {
            line.get(..what.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(what))
        };

        if begins("<!doctype html") || begins("<html") {
            Some(Self::Html)
        } else if begins("<?xml") || begins("<svg") || begins("<!doctype") {
            Some(Self::Xml)
        } else if begins("<?php") {
            Some(Self::Php)
        } else {
            None
        }
    }

    #[must_use]
    pub fn guessed(file_name: Option<&str>, first_line: &str) -> Self {
        file_name
            .and_then(Self::of_a_file_name)
            .or_else(|| Self::of_a_first_line(first_line))
            .unwrap_or_default()
    }

    pub(crate) fn of_a_fence(said: &str) -> Option<Self> {
        let said = said
            .trim_start_matches(['{', '.'])
            .split(|letter: char| letter.is_whitespace() || matches!(letter, ',' | '}'))
            .next()?
            .to_ascii_lowercase();

        Self::of_a_short_name(&said)
            .or_else(|| Self::named(&said))
            .or_else(|| (said == "console").then_some(Self::Shell))
    }

    #[must_use]
    pub const fn manners(self) -> Manners {
        let line_comment = match self {
            Self::C
            | Self::CSharp
            | Self::Cpp
            | Self::Glsl
            | Self::Go
            | Self::Hlsl
            | Self::Java
            | Self::JavaScript
            | Self::Kotlin
            | Self::Php
            | Self::Rust
            | Self::Scss
            | Self::Slang
            | Self::Swift
            | Self::TypeScript
            | Self::Wgsl
            | Self::Zig => Some("//"),
            Self::CMake
            | Self::Dockerfile
            | Self::Fish
            | Self::Ini
            | Self::Makefile
            | Self::Nix
            | Self::Perl
            | Self::PowerShell
            | Self::Python
            | Self::Ruby
            | Self::Shell
            | Self::Toml
            | Self::Yaml
            | Self::Assembly => Some("#"),
            Self::Haskell | Self::Lua | Self::Sql => Some("--"),
            Self::Plain
            | Self::Css
            | Self::Diff
            | Self::Html
            | Self::Json
            | Self::Markdown
            | Self::Xml => None,
        };
        let block_comment = match self {
            Self::Css => Some(("/*", "*/")),
            Self::Html | Self::Markdown | Self::Xml => Some(("<!--", "-->")),
            _ => None,
        };
        let goes_in_after = match self {
            Self::Python | Self::Yaml => BRACKETS_AND_COLON,
            Self::Plain | Self::Markdown | Self::Diff => &[],
            _ => BRACKETS,
        };

        Manners {
            line_comment,
            block_comment,
            goes_in_after,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Language;

    #[test]
    fn a_language_is_guessed_from_the_name_then_the_ending_then_how_the_file_begins() {
        let told: [(Option<&str>, &str, Language); 34] = [
            (Some("main.rs"), "", Language::Rust),
            (Some("MAIN.C"), "", Language::C),
            (Some("list.hpp"), "", Language::Cpp),
            (Some("Makefile"), "", Language::Makefile),
            (Some("Dockerfile"), "", Language::Dockerfile),
            (Some("Dockerfile.dev"), "", Language::Dockerfile),
            (Some("CMakeLists.txt"), "", Language::CMake),
            (Some(".bashrc"), "", Language::Shell),
            (Some("PKGBUILD"), "", Language::Shell),
            (Some("vde.service"), "", Language::Ini),
            (Some("app.desktop"), "", Language::Ini),
            (Some("Cargo.toml"), "", Language::Toml),
            (Some("Cargo.lock"), "", Language::Toml),
            (Some("page.svg"), "", Language::Xml),
            (Some("notes.txt"), "", Language::Plain),
            (Some(".hidden"), "", Language::Plain),
            (Some("run"), "#!/bin/sh", Language::Shell),
            (Some("run"), "#!/usr/bin/env python3", Language::Python),
            (
                Some("run"),
                "#!/usr/bin/env -S node --trace",
                Language::JavaScript,
            ),
            (Some("run"), "#!/usr/bin/perl -w", Language::Perl),
            (Some("run"), "#!/usr/bin/env fish", Language::Fish),
            (Some("run"), "#!/usr/bin/pwsh", Language::PowerShell),
            (Some("run"), "#!/usr/bin/lua5.4", Language::Lua),
            (Some("run"), "#!/usr/bin/ruby", Language::Ruby),
            (Some("run"), "#!/usr/bin/unheard-of", Language::Plain),
            (Some("page"), "<!DOCTYPE html>", Language::Html),
            (
                Some("page"),
                "\u{feff}<?xml version=\"1.0\"?>",
                Language::Xml,
            ),
            (Some("page"), "<!doctype book>", Language::Xml),
            (Some("index"), "<?php echo 1;", Language::Php),
            (Some("script.py"), "#!/bin/sh", Language::Python),
            (None, "#!/bin/bash", Language::Shell),
            (None, "words", Language::Plain),
            (Some("flake.nix"), "", Language::Nix),
            (Some("x.patch"), "", Language::Diff),
        ];

        for (name, first, wanted) in told {
            assert_eq!(Language::guessed(name, first), wanted, "{name:?} {first}");
        }
    }

    #[test]
    fn every_language_has_a_name_of_its_own_and_they_stand_in_order() {
        let names: Vec<String> = Language::ALL
            .iter()
            .map(|language| language.name().to_lowercase())
            .collect();

        assert!(names.is_sorted(), "{names:?}");

        for language in Language::ALL {
            assert_eq!(Language::named(language.name()), Some(language));
        }

        assert_eq!(Language::named("Plain text"), Some(Language::Plain));
        assert_eq!(Language::named("cobol"), None);
    }
}
