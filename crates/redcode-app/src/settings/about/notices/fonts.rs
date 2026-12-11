//! 1:1 port of `packages/app/src/settings/about/notices/fonts.ts`.

use serde::Serialize;

pub const OFL_1_1_TEXT: &str = "\
This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded, 
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
\"Font Software\" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

\"Reserved Font Name\" refers to any names specified as such after the
copyright statement(s).

\"Original Version\" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

\"Modified Version\" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

\"Author\" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FontFamilyNotice {
    pub name: &'static str,
    pub url: &'static str,
    pub copyright: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FontNotices {
    pub license: &'static str,
    pub families: &'static [FontFamilyNotice],
}

pub const FONT_FAMILIES: &[FontFamilyNotice] = &[
    FontFamilyNotice {
        name: "Carlito",
        url: "https://github.com/googlefonts/carlito",
        copyright: &[
            "Copyright 2013 The Carlito Project Authors (https://github.com/googlefonts/carlito), with Reserved Font Name \"Carlito\"",
        ],
    },
    FontFamilyNotice {
        name: "Caladea",
        url: "https://github.com/huertatipografica/Caladea",
        copyright: &[
            "Copyright 2012 The Caladea Project Authors (https://github.com/huertatipografica/Caladea)",
        ],
    },
    FontFamilyNotice {
        name: "Liberation Sans, Liberation Serif, Liberation Mono",
        url: "https://github.com/liberationfonts/liberation-fonts",
        copyright: &[
            "Digitized data copyright (c) 2010 Google Corporation",
            "with Reserved Font Arimo, Tinos and Cousine.",
            "Copyright (c) 2012 Red Hat, Inc.",
            "with Reserved Font Name Liberation.",
        ],
    },
    FontFamilyNotice {
        name: "Gelasio",
        url: "https://github.com/SorkinType/Gelasio",
        copyright: &[
            "Copyright 2022 The Gelasio Project Authors (https://github.com/SorkinType/Gelasio)",
        ],
    },
    FontFamilyNotice {
        name: "Comic Relief",
        url: "https://github.com/loudifier/Comic-Relief",
        copyright: &[
            "Copyright 2013 The Comic Relief Project Authors (https://github.com/loudifier/Comic-Relief)",
        ],
    },
    FontFamilyNotice {
        name: "Inter",
        url: "https://github.com/rsms/inter",
        copyright: &["Copyright 2020 The Inter Project Authors (https://github.com/rsms/inter)"],
    },
    FontFamilyNotice {
        name: "Roboto",
        url: "https://github.com/googlefonts/roboto-classic",
        copyright: &[
            "Copyright 2011 The Roboto Project Authors (https://github.com/googlefonts/roboto-classic)",
        ],
    },
    FontFamilyNotice {
        name: "Source Sans 3",
        url: "https://github.com/adobe-fonts/source-sans",
        copyright: &[
            "Copyright 2010-2020 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source'. All Rights Reserved. Source is a trademark of Adobe in the United States and/or other countries.",
        ],
    },
    FontFamilyNotice {
        name: "DM Sans",
        url: "https://github.com/googlefonts/dm-fonts",
        copyright: &[
            "Copyright 2014 The DM Sans Project Authors (https://github.com/googlefonts/dm-fonts)",
        ],
    },
    FontFamilyNotice {
        name: "DM Serif Display",
        url: "https://github.com/googlefonts/dm-fonts",
        copyright: &[
            "Copyright 2014-2018 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source'. All Rights Reserved. Source is a trademark of Adobe in the United States and/or other countries. Copyright 2019 Google LLC.",
        ],
    },
    FontFamilyNotice {
        name: "Open Sans",
        url: "https://github.com/googlefonts/opensans",
        copyright: &[
            "Copyright 2020 The Open Sans Project Authors (https://github.com/googlefonts/opensans)",
        ],
    },
    FontFamilyNotice {
        name: "Montserrat",
        url: "https://github.com/JulietaUla/Montserrat",
        copyright: &[
            "Copyright 2024 The Montserrat.Git Project Authors (https://github.com/JulietaUla/Montserrat.git)",
        ],
    },
    FontFamilyNotice {
        name: "Poppins",
        url: "https://github.com/itfoundry/Poppins",
        copyright: &[
            "Copyright 2020 The Poppins Project Authors (https://github.com/itfoundry/Poppins)",
        ],
    },
    FontFamilyNotice {
        name: "Oswald",
        url: "https://github.com/googlefonts/OswaldFont",
        copyright: &[
            "Copyright 2016 The Oswald Project Authors (https://github.com/googlefonts/OswaldFont)",
        ],
    },
    FontFamilyNotice {
        name: "Heebo",
        url: "https://github.com/OdedEzer/heebo",
        copyright: &[
            "Copyright 2014 The Heebo Project Authors (https://github.com/OdedEzer/heebo)",
        ],
    },
    FontFamilyNotice {
        name: "Noto Sans Arabic, Noto Naskh Arabic",
        url: "https://github.com/notofonts/arabic",
        copyright: &[
            "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/arabic)",
        ],
    },
    FontFamilyNotice {
        name: "Noto Sans Hebrew",
        url: "https://github.com/notofonts/hebrew",
        copyright: &[
            "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/hebrew)",
        ],
    },
];

/// The font families the Office previews ship, each with the copyright lines its own license file carries.
/// Every family is under the SIL Open Font License 1.1, so the license text is shown once.
pub const FONTS: FontNotices = FontNotices {
    license: OFL_1_1_TEXT,
    families: FONT_FAMILIES,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_bundle_contains_ofl_license_and_all_17_families() {
        assert!(FONTS.license.contains("SIL OPEN FONT LICENSE Version 1.1"));
        assert!(FONTS.license.contains("https://scripts.sil.org/OFL"));
        assert!(FONTS.license.contains("OTHER DEALINGS IN THE FONT SOFTWARE."));
        assert_eq!(FONTS.families.len(), 17);

        for family in FONTS.families {
            assert!(!family.name.is_empty());
            assert!(family.url.starts_with("https://github.com/"));
            assert!(!family.copyright.is_empty());
            for line in family.copyright {
                assert!(!line.is_empty());
            }
        }

        assert_eq!(FONTS.families[0].name, "Carlito");
        assert_eq!(FONTS.families[2].copyright.len(), 4);
        assert_eq!(FONTS.families[16].name, "Noto Sans Hebrew");
    }
}
