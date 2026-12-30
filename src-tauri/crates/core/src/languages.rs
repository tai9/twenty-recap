//! The languages a meeting can be in, the speech model of each, and where the models are.
use anyhow::{Context, Result, bail};
use recap_lang::{tr, trf};
use std::path::PathBuf;

/// Finds speech in the audio, in any language.
pub const VAD: &str = "silero_vad.onnx";
/// What comes with the app. The other models are downloaded when they are first wanted.
pub const BUNDLED: [&str; 3] = ["en-es-it-pt.tzf", "vi.tzf", VAD];

#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    /// In English.
    pub name: &'static str,
    pub native_name: &'static str,
    /// The name of its `Model`.
    pub file: &'static str,
    /// What the model calls it.
    pub model_code: &'static str,
}

/// A file of speech recognition for one or more languages.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub file: &'static str,
    /// Size and SHA-256 of `<file>.gz`, which is what is downloaded.
    pub gz_bytes: u64,
    pub gz_sha256: &'static str,
}

const fn speech(code: &'static str, name: &'static str, native_name: &'static str, file: &'static str, model_code: &'static str) -> Language {
    Language { code, name, native_name, file, model_code }
}

const fn model(file: &'static str, gz_bytes: u64, gz_sha256: &'static str) -> Model {
    Model { file, gz_bytes, gz_sha256 }
}

/// The app's own two, then by English name. Left out are the models' other ways of writing the same language: Japanese in
/// kana only, Hindi and Marathi without Latin letters, Uzbek with its Russian words in Cyrillic, and the Arabic dialects.
#[rustfmt::skip]
pub const LANGUAGES: &[Language] = &[
    speech("en", "English", "English", "en-es-it-pt.tzf", "en"),
    speech("vi", "Vietnamese", "Tiếng Việt", "vi.tzf", "vi"),
    speech("af", "Afrikaans", "Afrikaans", "nl-sv-no-da-is-af.tzf", "af"),
    speech("sq", "Albanian", "Shqip", "ro-sq.tzf", "sq"),
    speech("am", "Amharic", "አማርኛ", "am.tzf", "am"),
    speech("ar", "Arabic", "العربية", "ar.tzf", "ar"),
    speech("hy", "Armenian", "Հայերեն", "ka-hy.tzf", "hy"),
    speech("as", "Assamese", "অসমীয়া", "gu-bn-pa-si-or-as.tzf", "as"),
    speech("az", "Azerbaijani", "Azərbaycanca", "tr-az.tzf", "az"),
    speech("ba", "Bashkir", "Башҡортса", "tt-ba.tzf", "ba"),
    speech("be", "Belarusian", "Беларуская", "be.tzf", "be"),
    speech("bn", "Bengali", "বাংলা", "bn.tzf", "bn"),
    speech("bs", "Bosnian", "Bosanski", "bg-sr-hr-bs-sl-mk.tzf", "bs"),
    speech("bg", "Bulgarian", "Български", "bg-sr-hr-bs-sl-mk.tzf", "bg"),
    speech("my", "Burmese", "မြန်မာ", "my.tzf", "my"),
    speech("yue", "Cantonese", "粵語", "yue.tzf", "yue"),
    speech("zh-Hans", "Chinese (Simplified)", "简体中文", "zh.tzf", "zh-Hans"),
    speech("zh-Hant", "Chinese (Traditional)", "繁體中文", "zh.tzf", "zh-Hant"),
    speech("hr", "Croatian", "Hrvatski", "bg-sr-hr-bs-sl-mk.tzf", "hr"),
    speech("cs", "Czech", "Čeština", "pl-cs-sk.tzf", "cs"),
    speech("da", "Danish", "Dansk", "nl-sv-no-da-is-af.tzf", "da"),
    speech("nl", "Dutch", "Nederlands", "nl-sv-no-da-is-af.tzf", "nl"),
    speech("et", "Estonian", "Eesti", "hu-fi-et.tzf", "et"),
    speech("fi", "Finnish", "Suomi", "hu-fi-et.tzf", "fi"),
    speech("fr", "French", "Français", "fr-de.tzf", "fr"),
    speech("ka", "Georgian", "ქართული", "ka-hy.tzf", "ka"),
    speech("de", "German", "Deutsch", "fr-de.tzf", "de"),
    speech("el", "Greek", "Ελληνικά", "el.tzf", "el"),
    speech("gu", "Gujarati", "ગુજરાતી", "gu-bn-pa-si-or-as.tzf", "gu"),
    speech("he", "Hebrew", "עברית", "he.tzf", "he"),
    speech("hi", "Hindi", "हिन्दी", "hi-mr-ur.tzf", "hi"),
    speech("hu", "Hungarian", "Magyar", "hu-fi-et.tzf", "hu"),
    speech("is", "Icelandic", "Íslenska", "nl-sv-no-da-is-af.tzf", "is"),
    speech("id", "Indonesian", "Bahasa Indonesia", "id-ms.tzf", "id"),
    speech("it", "Italian", "Italiano", "en-es-it-pt.tzf", "it"),
    speech("ja", "Japanese", "日本語", "ja.tzf", "ja"),
    speech("kn", "Kannada", "ಕನ್ನಡ", "ta-te-kn-ml.tzf", "kn"),
    speech("kk", "Kazakh", "Қазақша", "kk-ky.tzf", "kk"),
    speech("km", "Khmer", "ខ្មែរ", "en-km.tzf", "km"),
    speech("ko", "Korean", "한국어", "ko.tzf", "ko"),
    speech("ku-Kurmanji", "Kurdish (Kurmanji)", "Kurdî (Kurmancî)", "ku.tzf", "ku-Kurmanji"),
    speech("ku-Sorani", "Kurdish (Sorani)", "کوردی (سۆرانی)", "ku.tzf", "ku-Sorani"),
    speech("ky", "Kyrgyz", "Кыргызча", "kk-ky.tzf", "ky"),
    speech("lo", "Lao", "ລາວ", "th-lo.tzf", "lo"),
    speech("lv", "Latvian", "Latviešu", "lt-lv.tzf", "lv"),
    speech("lt", "Lithuanian", "Lietuvių", "lt-lv.tzf", "lt"),
    speech("mk", "Macedonian", "Македонски", "bg-sr-hr-bs-sl-mk.tzf", "mk"),
    speech("ms", "Malay", "Bahasa Melayu", "id-ms.tzf", "ms"),
    speech("ml", "Malayalam", "മലയാളം", "ta-te-kn-ml.tzf", "ml"),
    speech("mr", "Marathi", "मराठी", "hi-mr-ur.tzf", "mr"),
    speech("mn", "Mongolian", "Монгол", "mn.tzf", "mn"),
    speech("nb", "Norwegian (Bokmål)", "Norsk bokmål", "nl-sv-no-da-is-af.tzf", "no-Bokmål"),
    speech("nn", "Norwegian (Nynorsk)", "Norsk nynorsk", "nl-sv-no-da-is-af.tzf", "no-Nynorsk"),
    speech("or", "Odia", "ଓଡ଼ିଆ", "gu-bn-pa-si-or-as.tzf", "or"),
    speech("fa", "Persian", "فارسی", "fa.tzf", "fa"),
    speech("pl", "Polish", "Polski", "pl-cs-sk.tzf", "pl"),
    speech("pt", "Portuguese", "Português", "en-es-it-pt.tzf", "pt"),
    speech("pa", "Punjabi", "ਪੰਜਾਬੀ", "gu-bn-pa-si-or-as.tzf", "pa"),
    speech("ro", "Romanian", "Română", "ro-sq.tzf", "ro"),
    speech("ru", "Russian", "Русский", "en-ru-uk.tzf", "ru"),
    speech("sr-Cyrl", "Serbian (Cyrillic)", "Српски (ћирилица)", "bg-sr-hr-bs-sl-mk.tzf", "sr"),
    speech("sr-Latn", "Serbian (Latin)", "Srpski (latinica)", "bg-sr-hr-bs-sl-mk.tzf", "sr_latn"),
    speech("si", "Sinhala", "සිංහල", "gu-bn-pa-si-or-as.tzf", "si"),
    speech("sk", "Slovak", "Slovenčina", "pl-cs-sk.tzf", "sk"),
    speech("sl", "Slovenian", "Slovenščina", "bg-sr-hr-bs-sl-mk.tzf", "sl"),
    speech("es", "Spanish", "Español", "en-es-it-pt.tzf", "es"),
    speech("sv", "Swedish", "Svenska", "nl-sv-no-da-is-af.tzf", "sv"),
    speech("tg", "Tajik", "Тоҷикӣ", "tg.tzf", "tg"),
    speech("ta", "Tamil", "தமிழ்", "ta-te-kn-ml.tzf", "ta"),
    speech("tt", "Tatar", "Татарча", "tt-ba.tzf", "tt"),
    speech("te", "Telugu", "తెలుగు", "ta-te-kn-ml.tzf", "te"),
    speech("th", "Thai", "ไทย", "th-lo.tzf", "th"),
    speech("tr", "Turkish", "Türkçe", "tr-az.tzf", "tr"),
    speech("tk", "Turkmen", "Türkmençe", "tk.tzf", "tk"),
    speech("uk", "Ukrainian", "Українська", "en-ru-uk.tzf", "uk"),
    speech("ur", "Urdu", "اردو", "hi-mr-ur.tzf", "ur"),
    speech("uz-Cyrl", "Uzbek (Cyrillic)", "Ўзбекча (кирилл)", "uz.tzf", "uz-Cyrl"),
    speech("uz-Latn", "Uzbek (Latin)", "O‘zbekcha (lotin)", "uz.tzf", "uz-Latn"),
];

/// Every model a language needs. The files of tinyasr/models at `download::SOURCE`.
#[rustfmt::skip]
pub const MODELS: &[Model] = &[
    model("am.tzf", 36730123, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827"),
    model("ar.tzf", 31288207, "5fe1ead077de58c3ad899b9ca8f25bf64797872ca8f8a380d41a8ed927e8cbb4"),
    model("be.tzf", 36771925, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744"),
    model("bg-sr-hr-bs-sl-mk.tzf", 36792926, "633afa5ce0d5f8395bf340c40d74135e8c688e9039d7a29b2f3793ceb1fe55a9"),
    model("bn.tzf", 35834382, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791"),
    model("el.tzf", 35845004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361"),
    model("en-es-it-pt.tzf", 32201841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20"),
    model("en-km.tzf", 30127841, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590"),
    model("en-ru-uk.tzf", 33400935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
    model("fa.tzf", 35815700, "aaec798b1752cac92070a21f76ade1eb5773d118990345006f92891978a81514"),
    model("fr-de.tzf", 32274593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226"),
    model("gu-bn-pa-si-or-as.tzf", 38290793, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d"),
    model("he.tzf", 37799563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365"),
    model("hi-mr-ur.tzf", 31845599, "5f537351717b1770462a9d5b5c073e02a8f861b7610afcf517f7b7127cff3840"),
    model("hu-fi-et.tzf", 37774766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353"),
    model("id-ms.tzf", 31307751, "6182c427226c7ac59e92690fb86cde8414eba8ecb41af1d048bfb19d0e552756"),
    model("ja.tzf", 38764152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7"),
    model("ka-hy.tzf", 36813389, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b"),
    model("kk-ky.tzf", 37766871, "8cebf29c2f128fbbeed46a93681f47303dc80d0418a723671ba56fe2c2da1f06"),
    model("ko.tzf", 37771646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0"),
    model("ku.tzf", 36787172, "9036cad19914bbdef6e57e75632c397bfea8a38fa2c247ac07098deb73e4b04a"),
    model("lt-lv.tzf", 36807639, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991"),
    model("mn.tzf", 36715471, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295"),
    model("my.tzf", 35838550, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce"),
    model("nl-sv-no-da-is-af.tzf", 38278216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234"),
    model("pl-cs-sk.tzf", 31813790, "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849"),
    model("ro-sq.tzf", 36809390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91"),
    model("ta-te-kn-ml.tzf", 38749394, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853"),
    model("tg.tzf", 36742404, "33eaf337b15c98673606e8865be06aa5847c329aed16fd623ac80cdf46592785"),
    model("th-lo.tzf", 36804890, "eb8454822468b5d6b84846cd51ad92b1714278d435cefb818f8b43de68916e5c"),
    model("tk.tzf", 36778359, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967"),
    model("tr-az.tzf", 31313514, "84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67"),
    model("tt-ba.tzf", 37754690, "ef115fb5378a2dfed47504c39383fb64a57561fdc417044e1732a2959b7feb7c"),
    model("uz.tzf", 34192850, "525696fb30a35ca5adb5615faec55553f451b9c2aa5401b33fa15bec2ae833b6"),
    model("vi.tzf", 36794081, "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb"),
    model("yue.tzf", 39728127, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e"),
    model("zh.tzf", 37248441, "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea"),
];

/// The language with this code; an error for the user when there is none.
pub fn find(code: &str) -> Result<&'static Language> {
    LANGUAGES.iter().find(|l| l.code == code).with_context(|| {
        trf!("This version of the app does not know the meeting language \"{code}\".", "Phiên bản này chưa có ngôn ngữ cuộc họp \"{code}\".")
    })
}

impl Language {
    pub fn model(&self) -> &'static Model {
        MODELS.iter().find(|m| m.file == self.file).expect("every language has a model")
    }
}

/// Where the models are on this computer.
#[derive(Clone, Debug)]
pub struct ModelFolders {
    pub bundled: PathBuf,
    pub downloaded: PathBuf,
}

impl ModelFolders {
    /// None: it has to be downloaded first.
    pub fn path(&self, language: &Language) -> Option<PathBuf> {
        let folder = if BUNDLED.contains(&language.file) { &self.bundled } else { &self.downloaded };
        Some(folder.join(language.file)).filter(|path| path.is_file())
    }

    pub fn vad(&self) -> PathBuf {
        self.bundled.join(VAD)
    }

    /// Fails with what to tell the user when `language` cannot be recorded in yet.
    pub fn require(&self, language: &Language) -> Result<PathBuf> {
        match self.path(language) {
            Some(path) => Ok(path),
            None if BUNDLED.contains(&language.file) => bail!(tr!(
                "A speech model that comes with the app is missing. Install the app again.",
                "Thiếu một mô hình nhận dạng giọng nói đi kèm ứng dụng. Hãy cài lại ứng dụng."
            )),
            None => bail!(trf!("{} has not been downloaded yet.", "Chưa tải ngôn ngữ {}.", language.native_name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_table_is_complete_and_in_order() {
        assert_eq!((LANGUAGES[0].code, LANGUAGES[1].code), ("en", "vi"));
        assert!(LANGUAGES[2..].is_sorted_by_key(|l| l.name));
        let codes: HashSet<_> = LANGUAGES.iter().map(|l| l.code).collect();
        assert_eq!(codes.len(), LANGUAGES.len());
        let used: HashSet<_> = LANGUAGES.iter().map(|l| l.model().file).collect();
        let all: HashSet<_> = MODELS.iter().map(|m| m.file).collect();
        assert_eq!(used, all);
        assert_eq!(all.len(), MODELS.len());
        assert!(MODELS.iter().all(|m| m.gz_sha256.len() == 64 && m.gz_bytes > 30_000_000));
    }

    #[test]
    fn spanish_italian_and_portuguese_come_with_english() {
        for code in ["en", "vi", "es", "it", "pt"] {
            assert!(BUNDLED.contains(&find(code).unwrap().file), "{code}");
        }
        assert!(!BUNDLED.contains(&find("fr").unwrap().file));
    }

    #[test]
    fn an_unknown_code_is_an_error() {
        for code in ["", "xx", "EN", "../vi"] {
            assert!(find(code).unwrap_err().to_string().contains("does not know"), "{code}");
        }
    }

    #[test]
    fn a_language_is_there_once_its_file_is() {
        let root = std::env::temp_dir().join(format!("recap-folders-{}", std::process::id()));
        let folders = ModelFolders { bundled: root.join("bundled"), downloaded: root.join("downloaded") };
        std::fs::create_dir_all(&folders.bundled).unwrap();
        std::fs::create_dir_all(&folders.downloaded).unwrap();
        let (french, german, english) = (find("fr").unwrap(), find("de").unwrap(), find("en").unwrap());
        assert_eq!(folders.require(french).unwrap_err().to_string(), "Français has not been downloaded yet.");
        assert!(folders.require(english).unwrap_err().to_string().contains("Install the app again"));
        std::fs::write(folders.downloaded.join("fr-de.tzf"), "x").unwrap();
        std::fs::write(folders.bundled.join("en-es-it-pt.tzf"), "x").unwrap();
        assert!([french, german, english].iter().all(|l| folders.require(l).is_ok()));
        std::fs::remove_dir_all(root).unwrap();
    }
}
