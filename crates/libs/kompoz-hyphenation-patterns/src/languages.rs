// The languages' patterns, a language behind its feature: written by `cargo xtask hyphen-patterns` from
// sources/languages.txt (don't edit it by hand).

use kompoz_text::line_break::HyphenationPatterns;

#[cfg(feature = "af")]
kompoz_text::hyphenation_patterns!(
    AF = HyphenationPatterns {
        tag: "af",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-af.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "as")]
kompoz_text::hyphenation_patterns!(
    AS = HyphenationPatterns {
        tag: "as",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-as.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "be")]
kompoz_text::hyphenation_patterns!(
    BE = HyphenationPatterns {
        tag: "be",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-be.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "bg")]
kompoz_text::hyphenation_patterns!(
    BG = HyphenationPatterns {
        tag: "bg",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-bg.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "bn")]
kompoz_text::hyphenation_patterns!(
    BN = HyphenationPatterns {
        tag: "bn",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-bn.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "cs")]
kompoz_text::hyphenation_patterns!(
    CS = HyphenationPatterns {
        tag: "cs",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-cs.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "cu")]
kompoz_text::hyphenation_patterns!(
    CU = HyphenationPatterns {
        tag: "cu",
        min_prefix: 1,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-cu.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "cy")]
kompoz_text::hyphenation_patterns!(
    CY = HyphenationPatterns {
        tag: "cy",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-cy.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "da")]
kompoz_text::hyphenation_patterns!(
    DA = HyphenationPatterns {
        tag: "da",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-da.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "de-1901")]
kompoz_text::hyphenation_patterns!(
    DE_1901 = HyphenationPatterns {
        tag: "de-1901",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-de-1901.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "de-1996")]
kompoz_text::hyphenation_patterns!(
    DE_1996 = HyphenationPatterns {
        tag: "de-1996",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-de-1996.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "de-ch-1901")]
kompoz_text::hyphenation_patterns!(
    DE_CH_1901 = HyphenationPatterns {
        tag: "de-ch-1901",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-de-ch-1901.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "el")]
kompoz_text::hyphenation_patterns!(
    EL = HyphenationPatterns {
        tag: "el",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-el.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "en-gb")]
kompoz_text::hyphenation_patterns!(
    EN_GB = HyphenationPatterns {
        tag: "en-gb",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-en-gb.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "en-us")]
kompoz_text::hyphenation_patterns!(
    EN_US = HyphenationPatterns {
        tag: "en-us",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-en-us.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "es")]
kompoz_text::hyphenation_patterns!(
    ES = HyphenationPatterns {
        tag: "es",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-es.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "et")]
kompoz_text::hyphenation_patterns!(
    ET = HyphenationPatterns {
        tag: "et",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-et.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "eu")]
kompoz_text::hyphenation_patterns!(
    EU = HyphenationPatterns {
        tag: "eu",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-eu.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "fr")]
kompoz_text::hyphenation_patterns!(
    FR = HyphenationPatterns {
        tag: "fr",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-fr.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "ga")]
kompoz_text::hyphenation_patterns!(
    GA = HyphenationPatterns {
        tag: "ga",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-ga.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "gl")]
kompoz_text::hyphenation_patterns!(
    GL = HyphenationPatterns {
        tag: "gl",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-gl.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "gu")]
kompoz_text::hyphenation_patterns!(
    GU = HyphenationPatterns {
        tag: "gu",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-gu.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "hi")]
kompoz_text::hyphenation_patterns!(
    HI = HyphenationPatterns {
        tag: "hi",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-hi.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "hr")]
kompoz_text::hyphenation_patterns!(
    HR = HyphenationPatterns {
        tag: "hr",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-hr.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "it")]
kompoz_text::hyphenation_patterns!(
    IT = HyphenationPatterns {
        tag: "it",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-it.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "ka")]
kompoz_text::hyphenation_patterns!(
    KA = HyphenationPatterns {
        tag: "ka",
        min_prefix: 1,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-ka.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "kn")]
kompoz_text::hyphenation_patterns!(
    KN = HyphenationPatterns {
        tag: "kn",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-kn.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "la")]
kompoz_text::hyphenation_patterns!(
    LA = HyphenationPatterns {
        tag: "la",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-la.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "lt")]
kompoz_text::hyphenation_patterns!(
    LT = HyphenationPatterns {
        tag: "lt",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-lt.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "ml")]
kompoz_text::hyphenation_patterns!(
    ML = HyphenationPatterns {
        tag: "ml",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-ml.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "mn-cyrl")]
kompoz_text::hyphenation_patterns!(
    MN_CYRL = HyphenationPatterns {
        tag: "mn-cyrl",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-mn-cyrl.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "mr")]
kompoz_text::hyphenation_patterns!(
    MR = HyphenationPatterns {
        tag: "mr",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-mr.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "nb")]
kompoz_text::hyphenation_patterns!(
    NB = HyphenationPatterns {
        tag: "nb",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-nb.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "nl")]
kompoz_text::hyphenation_patterns!(
    NL = HyphenationPatterns {
        tag: "nl",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-nl.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "nn")]
kompoz_text::hyphenation_patterns!(
    NN = HyphenationPatterns {
        tag: "nn",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-nn.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "or")]
kompoz_text::hyphenation_patterns!(
    OR = HyphenationPatterns {
        tag: "or",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-or.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "pa")]
kompoz_text::hyphenation_patterns!(
    PA = HyphenationPatterns {
        tag: "pa",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-pa.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "pl")]
kompoz_text::hyphenation_patterns!(
    PL = HyphenationPatterns {
        tag: "pl",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-pl.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "pt")]
kompoz_text::hyphenation_patterns!(
    PT = HyphenationPatterns {
        tag: "pt",
        min_prefix: 2,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-pt.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "sk")]
kompoz_text::hyphenation_patterns!(
    SK = HyphenationPatterns {
        tag: "sk",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-sk.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "sl")]
kompoz_text::hyphenation_patterns!(
    SL = HyphenationPatterns {
        tag: "sl",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-sl.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "sq")]
kompoz_text::hyphenation_patterns!(
    SQ = HyphenationPatterns {
        tag: "sq",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-sq.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "ta")]
kompoz_text::hyphenation_patterns!(
    TA = HyphenationPatterns {
        tag: "ta",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-ta.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "te")]
kompoz_text::hyphenation_patterns!(
    TE = HyphenationPatterns {
        tag: "te",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-te.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "tk")]
kompoz_text::hyphenation_patterns!(
    TK = HyphenationPatterns {
        tag: "tk",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-tk.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "uk")]
kompoz_text::hyphenation_patterns!(
    UK = HyphenationPatterns {
        tag: "uk",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-uk.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "und-ethi")]
kompoz_text::hyphenation_patterns!(
    UND_ETHI = HyphenationPatterns {
        tag: "und-ethi",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-und-ethi.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "ru")]
kompoz_text::hyphenation_patterns!(
    RU = HyphenationPatterns {
        tag: "ru",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-ru.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "sv")]
kompoz_text::hyphenation_patterns!(
    SV = HyphenationPatterns {
        tag: "sv",
        min_prefix: 1,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-sv.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "cop")]
kompoz_text::hyphenation_patterns!(
    COP = HyphenationPatterns {
        tag: "cop",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-cop.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "el-polyton")]
kompoz_text::hyphenation_patterns!(
    EL_POLYTON = HyphenationPatterns {
        tag: "el-polyton",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-el-polyton.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "eo")]
kompoz_text::hyphenation_patterns!(
    EO = HyphenationPatterns {
        tag: "eo",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-eo.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "fi-x-school")]
kompoz_text::hyphenation_patterns!(
    FI_X_SCHOOL = HyphenationPatterns {
        tag: "fi-x-school",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-fi-x-school.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "fur")]
kompoz_text::hyphenation_patterns!(
    FUR = HyphenationPatterns {
        tag: "fur",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-fur.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "grc")]
kompoz_text::hyphenation_patterns!(
    GRC = HyphenationPatterns {
        tag: "grc",
        min_prefix: 1,
        min_suffix: 1,
        hyb: include_bytes!("../data/hyph-grc.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "hsb")]
kompoz_text::hyphenation_patterns!(
    HSB = HyphenationPatterns {
        tag: "hsb",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-hsb.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "ia")]
kompoz_text::hyphenation_patterns!(
    IA = HyphenationPatterns {
        tag: "ia",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-ia.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "is")]
kompoz_text::hyphenation_patterns!(
    IS = HyphenationPatterns {
        tag: "is",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-is.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "kk")]
kompoz_text::hyphenation_patterns!(
    KK = HyphenationPatterns {
        tag: "kk",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-kk.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "kmr")]
kompoz_text::hyphenation_patterns!(
    KMR = HyphenationPatterns {
        tag: "kmr",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-kmr.hyb"),
        aliases: &["ku"],
    }
);

#[cfg(feature = "la-x-classic")]
kompoz_text::hyphenation_patterns!(
    LA_X_CLASSIC = HyphenationPatterns {
        tag: "la-x-classic",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-la-x-classic.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "la-x-liturgic")]
kompoz_text::hyphenation_patterns!(
    LA_X_LITURGIC = HyphenationPatterns {
        tag: "la-x-liturgic",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-la-x-liturgic.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "oc")]
kompoz_text::hyphenation_patterns!(
    OC = HyphenationPatterns {
        tag: "oc",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-oc.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "pi")]
kompoz_text::hyphenation_patterns!(
    PI = HyphenationPatterns {
        tag: "pi",
        min_prefix: 1,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-pi.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "pms")]
kompoz_text::hyphenation_patterns!(
    PMS = HyphenationPatterns {
        tag: "pms",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-pms.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "rm")]
kompoz_text::hyphenation_patterns!(
    RM = HyphenationPatterns {
        tag: "rm",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-rm.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "sa")]
kompoz_text::hyphenation_patterns!(
    SA = HyphenationPatterns {
        tag: "sa",
        min_prefix: 1,
        min_suffix: 3,
        hyb: include_bytes!("../data/hyph-sa.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "sh-cyrl")]
kompoz_text::hyphenation_patterns!(
    SH_CYRL = HyphenationPatterns {
        tag: "sh-cyrl",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-sh-cyrl.hyb"),
        aliases: &["sr-cyrl", "sr"],
    }
);

#[cfg(feature = "sh-latn")]
kompoz_text::hyphenation_patterns!(
    SH_LATN = HyphenationPatterns {
        tag: "sh-latn",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-sh-latn.hyb"),
        aliases: &["sr-latn", "bs", "sh"],
    }
);

#[cfg(feature = "tr")]
kompoz_text::hyphenation_patterns!(
    TR = HyphenationPatterns {
        tag: "tr",
        min_prefix: 2,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-tr.hyb"),
        aliases: &[],
    }
);

#[cfg(feature = "zh-latn-pinyin")]
kompoz_text::hyphenation_patterns!(
    ZH_LATN_PINYIN = HyphenationPatterns {
        tag: "zh-latn-pinyin",
        min_prefix: 1,
        min_suffix: 2,
        hyb: include_bytes!("../data/hyph-zh-latn-pinyin.hyb"),
        aliases: &[],
    }
);

/// The languages of this build (its features'), in the table's order: what `link_hyphenation_patterns!` anchors.
pub static KOMPOZ_HYPHENATION: &[&HyphenationPatterns] = &[
    #[cfg(feature = "af")]
    &AF,
    #[cfg(feature = "as")]
    &AS,
    #[cfg(feature = "be")]
    &BE,
    #[cfg(feature = "bg")]
    &BG,
    #[cfg(feature = "bn")]
    &BN,
    #[cfg(feature = "cs")]
    &CS,
    #[cfg(feature = "cu")]
    &CU,
    #[cfg(feature = "cy")]
    &CY,
    #[cfg(feature = "da")]
    &DA,
    #[cfg(feature = "de-1901")]
    &DE_1901,
    #[cfg(feature = "de-1996")]
    &DE_1996,
    #[cfg(feature = "de-ch-1901")]
    &DE_CH_1901,
    #[cfg(feature = "el")]
    &EL,
    #[cfg(feature = "en-gb")]
    &EN_GB,
    #[cfg(feature = "en-us")]
    &EN_US,
    #[cfg(feature = "es")]
    &ES,
    #[cfg(feature = "et")]
    &ET,
    #[cfg(feature = "eu")]
    &EU,
    #[cfg(feature = "fr")]
    &FR,
    #[cfg(feature = "ga")]
    &GA,
    #[cfg(feature = "gl")]
    &GL,
    #[cfg(feature = "gu")]
    &GU,
    #[cfg(feature = "hi")]
    &HI,
    #[cfg(feature = "hr")]
    &HR,
    #[cfg(feature = "it")]
    &IT,
    #[cfg(feature = "ka")]
    &KA,
    #[cfg(feature = "kn")]
    &KN,
    #[cfg(feature = "la")]
    &LA,
    #[cfg(feature = "lt")]
    &LT,
    #[cfg(feature = "ml")]
    &ML,
    #[cfg(feature = "mn-cyrl")]
    &MN_CYRL,
    #[cfg(feature = "mr")]
    &MR,
    #[cfg(feature = "nb")]
    &NB,
    #[cfg(feature = "nl")]
    &NL,
    #[cfg(feature = "nn")]
    &NN,
    #[cfg(feature = "or")]
    &OR,
    #[cfg(feature = "pa")]
    &PA,
    #[cfg(feature = "pl")]
    &PL,
    #[cfg(feature = "pt")]
    &PT,
    #[cfg(feature = "sk")]
    &SK,
    #[cfg(feature = "sl")]
    &SL,
    #[cfg(feature = "sq")]
    &SQ,
    #[cfg(feature = "ta")]
    &TA,
    #[cfg(feature = "te")]
    &TE,
    #[cfg(feature = "tk")]
    &TK,
    #[cfg(feature = "uk")]
    &UK,
    #[cfg(feature = "und-ethi")]
    &UND_ETHI,
    #[cfg(feature = "ru")]
    &RU,
    #[cfg(feature = "sv")]
    &SV,
    #[cfg(feature = "cop")]
    &COP,
    #[cfg(feature = "el-polyton")]
    &EL_POLYTON,
    #[cfg(feature = "eo")]
    &EO,
    #[cfg(feature = "fi-x-school")]
    &FI_X_SCHOOL,
    #[cfg(feature = "fur")]
    &FUR,
    #[cfg(feature = "grc")]
    &GRC,
    #[cfg(feature = "hsb")]
    &HSB,
    #[cfg(feature = "ia")]
    &IA,
    #[cfg(feature = "is")]
    &IS,
    #[cfg(feature = "kk")]
    &KK,
    #[cfg(feature = "kmr")]
    &KMR,
    #[cfg(feature = "la-x-classic")]
    &LA_X_CLASSIC,
    #[cfg(feature = "la-x-liturgic")]
    &LA_X_LITURGIC,
    #[cfg(feature = "oc")]
    &OC,
    #[cfg(feature = "pi")]
    &PI,
    #[cfg(feature = "pms")]
    &PMS,
    #[cfg(feature = "rm")]
    &RM,
    #[cfg(feature = "sa")]
    &SA,
    #[cfg(feature = "sh-cyrl")]
    &SH_CYRL,
    #[cfg(feature = "sh-latn")]
    &SH_LATN,
    #[cfg(feature = "tr")]
    &TR,
    #[cfg(feature = "zh-latn-pinyin")]
    &ZH_LATN_PINYIN,
];
