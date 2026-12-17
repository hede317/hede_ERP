//! 请求语言解析：`?lang=` > `X-Locale` > `Accept-Language` > 默认中文。

use axum::http::HeaderMap;
use hede_ERP_common::i18n::Locale;

pub fn resolve(headers: &HeaderMap, query_lang: Option<&str>) -> Locale {
    let header_locale = headers
        .get("x-locale")
        .and_then(|value| value.to_str().ok());
    let accept = headers
        .get("accept-language")
        .and_then(|value| value.to_str().ok());
    Locale::resolve(query_lang, header_locale, accept)
}
