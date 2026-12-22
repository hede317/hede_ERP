//! 六语言国际化底座：zh-CN / en-US / pt-BR / fr-FR / ur-PK（RTL）/ bn-BD。
//! 后端消息目录用静态表实现（编译期检查，零运行时依赖），
//! 领域数据（菜单、会计科目、状态标签等）的翻译存于 `sys_i18n_entry` 表。

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Locale {
    Zh,
    En,
    Pt,
    Fr,
    Ur,
    Bn,
}

impl Locale {
    pub const ALL: [Locale; 6] = [
        Locale::Zh,
        Locale::En,
        Locale::Pt,
        Locale::Fr,
        Locale::Ur,
        Locale::Bn,
    ];

    /// BCP-47 标签（同时用作 `sys_i18n_entry.locale` 的主键值）。
    pub fn code(self) -> &'static str {
        match self {
            Locale::Zh => "zh-CN",
            Locale::En => "en-US",
            Locale::Pt => "pt-BR",
            Locale::Fr => "fr-FR",
            Locale::Ur => "ur-PK",
            Locale::Bn => "bn-BD",
        }
    }

    /// 短代码（URL 参数 `lang=zh|en|pt|fr|ur|bn`）。
    pub fn short(self) -> &'static str {
        match self {
            Locale::Zh => "zh",
            Locale::En => "en",
            Locale::Pt => "pt",
            Locale::Fr => "fr",
            Locale::Ur => "ur",
            Locale::Bn => "bn",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Locale::Zh => "简体中文",
            Locale::En => "English",
            Locale::Pt => "Português",
            Locale::Fr => "Français",
            Locale::Ur => "اردو",
            Locale::Bn => "বাংলা",
        }
    }

    pub fn english_name(self) -> &'static str {
        match self {
            Locale::Zh => "Chinese (Simplified)",
            Locale::En => "English",
            Locale::Pt => "Portuguese (Brazil)",
            Locale::Fr => "French",
            Locale::Ur => "Urdu",
            Locale::Bn => "Bengali",
        }
    }

    /// 乌尔都语为从右到左书写。
    pub fn is_rtl(self) -> bool {
        matches!(self, Locale::Ur)
    }

    pub fn from_code(raw: &str) -> Option<Locale> {
        let value = raw.trim().to_ascii_lowercase();
        if value.is_empty() {
            return None;
        }
        let head = value
            .split(|c| c == ',' || c == '-' || c == '_' || c == ';')
            .next()
            .unwrap_or("");
        match head {
            "zh" => Some(Locale::Zh),
            "en" => Some(Locale::En),
            "pt" => Some(Locale::Pt),
            "fr" => Some(Locale::Fr),
            "ur" => Some(Locale::Ur),
            "bn" => Some(Locale::Bn),
            _ => None,
        }
    }

    /// 解析顺序：`?lang=` 参数 > `X-Locale` 请求头 > `Accept-Language` > 默认中文。
    pub fn resolve(query_lang: Option<&str>, header_locale: Option<&str>, accept: Option<&str>) -> Locale {
        if let Some(found) = query_lang.and_then(Locale::from_code) {
            return found;
        }
        if let Some(found) = header_locale.and_then(Locale::from_code) {
            return found;
        }
        if let Some(accept) = accept {
            // Accept-Language: pt-BR,pt;q=0.9,en;q=0.8 —— 按 q 值降序尝试
            let mut candidates: Vec<(f32, &str)> = accept
                .split(',')
                .filter_map(|part| {
                    let mut segs = part.trim().split(';');
                    let tag = segs.next()?.trim();
                    let q = segs
                        .find_map(|s| s.trim().strip_prefix("q=").and_then(|v| v.parse::<f32>().ok()))
                        .unwrap_or(1.0);
                    Some((q, tag))
                })
                .collect();
            candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            for (_, tag) in candidates {
                if let Some(found) = Locale::from_code(tag) {
                    return found;
                }
            }
        }
        Locale::Zh
    }
}

#[derive(Debug, Serialize)]
pub struct LocaleInfo {
    pub code: &'static str,
    pub short: &'static str,
    pub native: &'static str,
    pub english: &'static str,
    pub rtl: bool,
}

pub fn locales() -> Vec<LocaleInfo> {
    Locale::ALL
        .iter()
        .map(|locale| LocaleInfo {
            code: locale.code(),
            short: locale.short(),
            native: locale.native_name(),
            english: locale.english_name(),
            rtl: locale.is_rtl(),
        })
        .collect()
}

/// 取消息目录中某个 key 在指定语言下的文案；缺失时返回 key 本身。
pub fn t(locale: Locale, key: &str) -> &'static str {
    match lookup(key) {
        Some(texts) => texts[locale as usize],
        None => {
            // 仅用于错误兜底，避免 panic；返回静态占位
            match key {
                _ => "i18n:missing-key",
            }
        }
    }
}

fn pick(locale: Locale, texts: [&'static str; 6]) -> &'static str {
    texts[locale as usize]
}

fn lookup(key: &str) -> Option<[&'static str; 6]> {
    // 顺序：[zh-CN, en-US, pt-BR, fr-FR, ur-PK, bn-BD]
    let texts = match key {
        "ok" => ["操作成功", "Success", "Operação concluída", "Opération réussie", "آپریشن کامیاب رہا", "অপারেশন সফল হয়েছে"],
        "query.ok" => ["查询成功", "Query succeeded", "Consulta realizada", "Requête réussie", "استفسار کامیاب", "অনুসন্ধান সফল"],
        "auth.unauthorized" => ["未登录", "Not logged in", "Não autenticado", "Non connecté", "لاگ ان نہیں ہیں", "লগইন করা হয়নি"],
        "auth.expired" => ["登录状态已失效", "Session expired", "Sessão expirada", "Session expirée", "سیشن کی مدت ختم ہو گئی", "সেশনের মেয়াদ শেষ হয়েছে"],
        "auth.logout_ok" => ["退出成功", "Logged out", "Sessão terminada", "Déconnexion réussie", "کامیابی سے لاگ آؤٹ ہو گئے", "সফলভাবে লগআউট হয়েছে"],
        "auth.tenant_required" => ["租户编号不能为空", "Tenant ID is required", "O ID do inquilino é obrigatório", "L'identifiant du locataire est requis", "کرایہ دار کا نمبر لازمی ہے", "টেন্যান্ট আইডি আবশ্যক"],
        "auth.username_required" => ["用户名不能为空", "Username is required", "O nome de usuário é obrigatório", "Le nom d'utilisateur est requis", "صارف نام لازمی ہے", "ব্যবহারকারীর নাম আবশ্যক"],
        "auth.password_required" => ["密码不能为空", "Password is required", "A senha é obrigatória", "Le mot de passe est requis", "پاس ورڈ لازمی ہے", "পাসওয়ার্ড আবশ্যক"],
        "auth.captcha_required" => ["验证码不能为空", "Captcha is required", "O código de verificação é obrigatório", "Le code de vérification est requis", "کیپچا لازمی ہے", "ক্যাপচা আবশ্যক"],
        "auth.captcha_unavailable" => ["验证码服务暂不可用", "Captcha service unavailable", "Serviço de captcha indisponível", "Service de captcha indisponible", "کیپچا سروس فی الحال دستیاب نہیں", "ক্যাপচা পরিষেবা সাময়িকভাবে অনুপলব্ধ"],
        "auth.captcha_invalid" => ["验证码已失效", "Captcha has expired", "Captcha expirado", "Captcha expiré", "کیپچا کی مدت ختم ہو گئی", "ক্যাপচার মেয়াদ শেষ হয়েছে"],
        "auth.captcha_expired" => ["验证码已过期", "Captcha expired", "Captcha expirado", "Captcha expiré", "کیپچا میعاد سے باہر", "ক্যাপচার মেয়াদ শেষ"],
        "auth.captcha_wrong" => ["验证码错误", "Incorrect captcha", "Captcha incorreto", "Code de vérification incorrect", "کیپچا غلط ہے", "ক্যাপচা ভুল"],
        "auth.captcha_render" => ["验证码生成失败", "Failed to generate captcha", "Falha ao gerar o captcha", "Échec de la génération du captcha", "کیپچا بنانے میں ناکامی", "ক্যাপচা তৈরি ব্যর্থ"],
        "auth.user_query_failed" => ["用户查询失败", "Failed to query user", "Falha ao consultar usuário", "Échec de la recherche de l'utilisateur", "صارف کی تلاش ناکام", "ব্যবহারকারী অনুসন্ধান ব্যর্থ"],
        "auth.user_not_found" => ["用户不存在", "User not found", "Usuário não encontrado", "Utilisateur introuvable", "صارف موجود نہیں", "ব্যবহারকারী পাওয়া যায়নি"],
        "auth.user_disabled" => ["用户已被停用", "User is disabled", "Usuário desativado", "Utilisateur désactivé", "صارف غیر فعال کر دیا گیا ہے", "ব্যবহারকারী নিষ্ক্রিয় করা হয়েছে"],
        "auth.password_wrong" => ["密码错误", "Incorrect password", "Senha incorreta", "Mot de passe incorrect", "پاس ورڈ غلط ہے", "পাসওয়ার্ড ভুল"],
        "auth.token_failed" => ["令牌签发失败", "Failed to issue token", "Falha ao emitir token", "Échec de l'émission du jeton", "ٹوکن جاری کرنے میں ناکامی", "টোকেন ইস্যু ব্যর্থ"],
        "fin.account_not_found" => ["会计科目不存在", "Account not found", "Conta contábil não encontrada", "Compte comptable introuvable", "اکاؤنٹ موجود نہیں", "হিসাব পাওয়া যায়নি"],
        "fin.account_code_dup" => ["科目编码已存在", "Account code already exists", "Código de conta já existe", "Code de compte déjà utilisé", "اکاؤنٹ کوڈ پہلے سے موجود ہے", "অ্যাকাউন্ট কোড ইতিমধ্যে বিদ্যমান"],
        "fin.account_has_children" => ["该科目存在下级科目，不能删除", "Account has child accounts and cannot be deleted", "A conta possui subcontas e não pode ser excluída", "Le compte a des sous-comptes et ne peut pas être supprimé", "اس اکاؤنٹ کے ذیلی اکاؤنٹس ہیں، حذف نہیں ہو سکتا", "এই হিসাবে উপ-হিসাব রয়েছে, মুছে ফেলা যাবে না"],
        "fin.account_used" => ["该科目已有凭证分录，不能删除", "Account is used by vouchers and cannot be deleted", "A conta é usada por comprovantes e não pode ser excluída", "Le compte est utilisé par des pièces et ne peut pas être supprimé", "یہ اکاؤنٹ واؤچرز میں استعمال ہو چکا ہے، حذف نہیں ہو سکتا", "এই হিসাব ভাউচারে ব্যবহৃত হয়েছে, মুছে ফেলা যাবে না"],
        "fin.voucher_not_found" => ["记账凭证不存在", "Voucher not found", "Comprovante contábil não encontrado", "Pièce comptable introuvable", "واؤچر موجود نہیں", "ভাউচার পাওয়া যায়নি"],
        "fin.voucher_empty" => ["凭证至少需要两条分录", "A voucher requires at least two lines", "O comprovante requer pelo menos duas linhas", "Une pièce comptable nécessite au moins deux lignes", "واؤچر میں کم از کم دو اندراج درکار ہیں", "ভাউচারে কমপক্ষে দুটি এন্ট্রি প্রয়োজন"],
        "fin.voucher_unbalanced" => ["借贷不平衡，借方合计必须等于贷方合计", "Debits and credits are not balanced", "Débitos e créditos não estão equilibrados", "Les débits et crédits ne sont pas équilibrés", "ڈیبٹ اور کریڈٹ برابر نہیں ہیں", "ডেবিট ও ক্রেডিট সমান নয়"],
        "fin.voucher_zero" => ["凭证金额不能为零", "Voucher amount must not be zero", "O valor do comprovante não pode ser zero", "Le montant de la pièce ne peut pas être nul", "واؤچر کی رقم صفر نہیں ہو سکتی", "ভাউচারের পরিমাণ শূন্য হতে পারে না"],
        "fin.voucher_posted_locked" => ["已过账凭证不可修改或删除", "Posted vouchers cannot be modified or deleted", "Comprovantes lançados não podem ser alterados nem excluídos", "Les pièces comptabilisées ne peuvent être modifiées ni supprimées", "پوسٹ شدہ واؤچر تبدیل یا حذف نہیں کیے جا سکتے", "পোস্ট করা ভাউচার পরিবর্তন বা মুছে ফেলা যাবে না"],
        "fin.voucher_posted" => ["凭证过账成功", "Voucher posted", "Comprovante lançado com sucesso", "Pièce comptabilisée", "واؤچر کامیابی سے پوسٹ ہو گیا", "ভাউচার পোস্ট হয়েছে"],
        "fin.voucher_already_posted" => ["凭证已过账", "Voucher is already posted", "Comprovante já lançado", "Pièce déjà comptabilisée", "واؤچر پہلے ہی پوسٹ ہو چکا ہے", "ভাউচার ইতিমধ্যে পোস্ট করা হয়েছে"],
        "fin.voucher_not_posted" => ["凭证尚未过账", "Voucher is not posted", "Comprovante não lançado", "Pièce non comptabilisée", "واؤچر ابھی پوسٹ نہیں ہوا", "ভাউচার এখনও পোস্ট করা হয়নি"],
        "fin.voucher_unposted" => ["凭证已反过账", "Voucher posting reversed", "Lançamento estornado", "Comptabilisation annulée", "واؤچر کی پوسٹنگ واپس کر دی گئی", "ভাউচার পোস্টিং বাতিল হয়েছে"],
        "fin.line_account_required" => ["凭证分录必须选择会计科目", "Each voucher line must select an account", "Cada linha deve selecionar uma conta", "Chaque ligne doit sélectionner un compte", "ہر اندراج کے لیے اکاؤنٹ منتخب کرنا لازمی ہے", "প্রতিটি এন্ট্রিতে একটি হিসাব নির্বাচন করতে হবে"],
        "fin.line_amount_invalid" => ["每条分录的借方或贷方只能填写一个正数金额", "Each line must have exactly one positive debit or credit amount", "Cada linha deve ter exatamente um valor positivo em débito ou crédito", "Chaque ligne doit avoir un seul montant positif au débit ou au crédit", "ہر اندراج میں صرف ایک مثبت ڈیبٹ یا کریڈٹ رقم ہونی چاہیے", "প্রতিটি এন্ট্রিতে শুধুমাত্র একটি ধনাত্মক ডেবিট বা ক্রেডিট পরিমাণ থাকতে হবে"],
        "fin.period_not_found" => ["未找到对应会计期间", "Accounting period not found", "Período contábil não encontrado", "Période comptable introuvable", "اکاؤنٹنگ مدت نہیں ملی", "হিসাবকাল পাওয়া যায়নি"],
        "fin.period_closed" => ["会计期间已关账，不能记账", "Accounting period is closed", "Período contábil encerrado", "Période comptable clôturée", "اکاؤنٹنگ مدت بند ہے", "হিসাবকাল বন্ধ করা আছে"],
        "fin.amount_invalid" => ["金额必须大于 0", "Amount must be greater than 0", "O valor deve ser maior que zero", "Le montant doit être supérieur à 0", "رقم صفر سے زیادہ ہونی چاہیے", "পরিমাণ শূন্যের বেশি হতে হবে"],
        "fin.receipt_not_found" => ["收款单不存在", "Receipt not found", "Recibo não encontrado", "Reçu introuvable", "رسید موجود نہیں", "রসিদ পাওয়া যায়নি"],
        "fin.client_required" => ["请选择客户", "Please select a customer", "Selecione um cliente", "Veuillez sélectionner un client", "براہ کرم گاہک منتخب کریں", "অনুগ্রহ করে একজন গ্রাহক নির্বাচন করুন"],
        "fin.client_not_found" => ["客户不存在", "Customer not found", "Cliente não encontrado", "Client introuvable", "گاہک موجود نہیں", "গ্রাহক পাওয়া যায়নি"],
        "fin.posting_account_missing" => ["缺少过账所需的基础科目（1002/1122/2202），请先维护会计科目", "Posting accounts (1002/1122/2202) are missing; please set up the chart of accounts first", "Faltam contas contábeis obrigatórias (1002/1122/2202)", "Les comptes de contrepartie (1002/1122/2202) sont manquants", "پوسٹنگ کے لیے بنیادی اکاؤنٹس (1002/1122/2202) غائب ہیں", "পোস্টিংয়ের জন্য প্রয়োজনীয় হিসাব (1002/1122/2202) অনুপস্থিত"],
        "gen.table_not_found" => ["数据表不存在", "Table not found", "Tabela não encontrada", "Table introuvable", "ٹیبل موجود نہیں", "টেবিল পাওয়া যায়নি"],
        "gen.record_not_found" => ["记录不存在", "Record not found", "Registro não encontrado", "Enregistrement introuvable", "ریکارڈ موجود نہیں", "রেকর্ড পাওয়া যায়নি"],
        "gen.column_invalid" => ["字段不存在或不允许写入", "Field does not exist or is not writable", "Campo inexistente ou não gravável", "Champ inexistant ou non modifiable", "فیلڈ موجود نہیں یا قابل تحریر نہیں", "ফিল্ড নেই বা লেখার যোগ্য নয়"],
        "gen.no_primary_key" => ["该表没有单列主键，无法按主键操作", "Table has no single-column primary key", "A tabela não possui chave primária de coluna única", "La table n'a pas de clé primaire à colonne unique", "ٹیبل میں واحد کالم کی پرائمری کی نہیں ہے", "টেবিলে একক-কলাম প্রাইমারি কী নেই"],
        "gen.create_failed" => ["新增失败", "Create failed", "Falha ao criar", "Échec de la création", "تخلیق ناکام", "তৈরি ব্যর্থ"],
        "gen.update_failed" => ["修改失败", "Update failed", "Falha ao atualizar", "Échec de la mise à jour", "ترمیم ناکام", "আপডেট ব্যর্থ"],
        "gen.delete_failed" => ["删除失败", "Delete failed", "Falha ao excluir", "Échec de la suppression", "حذف ناکام", "মুছে ফেলা ব্যর্থ"],
        "gen.write_empty" => ["没有可写入的字段", "No writable fields provided", "Nenhum campo gravável informado", "Aucun champ modifiable fourni", "کوئی قابل تحریر فیلڈ نہیں", "কোনো লেখার যোগ্য ফিল্ড নেই"],
        "auth.forbidden" => ["无权限执行该操作", "You do not have permission to perform this action", "Você não tem permissão para executar esta ação", "Vous n'avez pas la permission d'effectuer cette action", "آپ کو یہ عمل کرنے کی اجازت نہیں ہے", "এই কাজটি করার অনুমতি আপনার নেই"],
        "sys.bad_request" => ["请求参数不完整或格式不正确", "Request parameters are incomplete or invalid", "Parâmetros da requisição incompletos ou inválidos", "Paramètres de requête incomplets ou invalides", "درخواست کے پیرامیٹرز نامکمل یا غلط ہیں", "অনুরোধের প্যারামিটার অসম্পূর্ণ বা অবৈধ"],
        "sys.user_exists" => ["用户名已存在", "Username already exists", "Nome de usuário já existe", "Nom d'utilisateur déjà utilisé", "صارف نام پہلے سے موجود ہے", "ব্যবহারকারীর নাম ইতিমধ্যে বিদ্যমান"],
        "sys.user_not_found" => ["用户不存在", "User not found", "Usuário não encontrado", "Utilisateur introuvable", "صارف موجود نہیں", "ব্যবহারকারী পাওয়া যায়নি"],
        "sys.role_not_found" => ["角色不存在", "Role not found", "Função não encontrada", "Rôle introuvable", "رول موجود نہیں", "ভূমিকা পাওয়া যায়নি"],
        "sys.menu_not_found" => ["菜单不存在", "Menu not found", "Menu não encontrado", "Menu introuvable", "مینو موجود نہیں", "মেনু পাওয়া যায়নি"],
        "sys.admin_locked" => ["内置管理员账号或角色不可停用或删除", "The built-in administrator account or role cannot be disabled or deleted", "A conta ou função de administrador integrada não pode ser desativada nem excluída", "Le compte ou rôle administrateur intégré ne peut être désactivé ni supprimé", "بلٹ ان ایڈمنسٹریٹر اکاؤنٹ یا رول کو غیر فعال یا حذف نہیں کیا جا سکتا", "অন্তর্নির্মিত প্রশাসক অ্যাকাউন্ট বা ভূমিকা নিষ্ক্রিয় বা মুছে ফেলা যাবে না"],
        "sys.role_key_dup" => ["角色标识已存在", "Role key already exists", "Chave de função já existe", "Clé de rôle déjà utilisée", "رول کی پہچان پہلے سے موجود ہے", "ভূমিকার কী ইতিমধ্যে বিদ্যমান"],
        "sys.role_in_use" => ["角色已分配给用户，不能删除", "Role is assigned to users and cannot be deleted", "A função está atribuída a usuários e não pode ser excluída", "Le rôle est attribué à des utilisateurs et ne peut pas être supprimé", "رول صارفین کو تفویض شدہ ہے، حذف نہیں ہو سکتا", "ভূমিকাটি ব্যবহারকারীদের বরাদ্দ করা আছে, মুছে ফেলা যাবে না"],
        "sys.menu_has_children" => ["该菜单存在下级菜单，不能删除", "Menu has child menus and cannot be deleted", "O menu possui submenus e não pode ser excluído", "Le menu a des sous-menus et ne peut pas être supprimé", "اس مینو کے ذیلی مینوز ہیں، حذف نہیں ہو سکتا", "এই মেনুতে উপ-মেনু রয়েছে, মুছে ফেলা যাবে না"],
        "sys.password_too_short" => ["密码长度不能少于 6 位", "Password must be at least 6 characters long", "A senha deve ter pelo menos 6 caracteres", "Le mot de passe doit contenir au moins 6 caractères", "پاس ورڈ کم از کم 6 حروف پر مشتمل ہونا چاہیے", "পাসওয়ার্ড কমপক্ষে ৬ অক্ষরের হতে হবে"],
        "sys.role_key_required" => ["角色名称与角色标识不能为空", "Role name and role key are required", "Nome e chave da função são obrigatórios", "Le nom et la clé du rôle sont obligatoires", "رول کا نام اور پہچان لازمی ہیں", "ভূমিকার নাম ও কী আবশ্যক"],
        "sys.user_required" => ["用户名与昵称不能为空", "Username and nickname are required", "Nome de usuário e apelido são obrigatórios", "Le nom d'utilisateur et le surnom sont obligatoires", "صارف نام اور عرفیت لازمی ہیں", "ব্যবহারকারীর নাম ও ডাকনাম আবশ্যক"],
        "sys.menu_required" => ["菜单名称不能为空", "Menu name is required", "O nome do menu é obrigatório", "Le nom du menu est obligatoire", "مینو کا نام لازمی ہے", "মেনুর নাম আবশ্যক"],
        "sys.system_menu_locked" => ["内置基础菜单不可删除", "Built-in core menus cannot be deleted", "Menus básicos integrados não podem ser excluídos", "Les menus de base intégrés ne peuvent pas être supprimés", "بلٹ ان بنیادی مینوز حذف نہیں کیے جا سکتے", "অন্তর্নির্মিত মূল মেনু মুছে ফেলা যাবে না"],
        "pu.order_not_found" => ["采购订单不存在", "Purchase order not found", "Pedido de compra não encontrado", "Commande d'achat introuvable", "خریداری کا آرڈر موجود نہیں", "ক্রয় আদেশ পাওয়া যায়নি"],
        "pu.order_locked" => ["当前状态的采购订单不可修改或删除", "Purchase order cannot be modified or deleted in its current status", "O pedido de compra não pode ser alterado nem excluído no estado atual", "La commande d'achat ne peut être modifiée ni supprimée dans son état actuel", "موجودہ حالت میں خریداری کا آرڈر تبدیل یا حذف نہیں کیا جا سکتا", "বর্তমান অবস্থায় ক্রয় আদেশ পরিবর্তন বা মুছে ফেলা যাবে না"],
        "pu.invalid_status" => ["当前状态不允许该操作", "This operation is not allowed in the current status", "Operação não permitida no estado atual", "Opération non autorisée dans l'état actuel", "موجودہ حالت میں یہ عمل جائز نہیں", "বর্তমান অবস্থায় এই কাজটি অনুমোদিত নয়"],
        "pu.lines_required" => ["请至少添加一行物料明细", "Please add at least one material line", "Adicione pelo menos uma linha de material", "Veuillez ajouter au moins une ligne de matériau", "براہ کرم کم از کم ایک مٹیریل لائن شامل کریں", "অনুগ্রহ করে কমপক্ষে একটি উপাদান লাইন যোগ করুন"],
        "pu.line_invalid" => ["明细行的物料、数量或单价不合法", "A line has an invalid material, quantity or unit price", "Uma linha possui material, quantidade ou preço unitário inválido", "Une ligne contient un matériau, une quantité ou un prix unitaire invalide", "کسی لائن کا مٹیریل، مقدار یا فی یونٹ قیمت غلط ہے", "কোনো লাইনের উপাদান, পরিমাণ বা একক মূল্য অবৈধ"],
        "pu.vendor_required" => ["请选择供应商", "Please select a supplier", "Selecione um fornecedor", "Veuillez sélectionner un fournisseur", "براہ کرم سپلائر منتخب کریں", "অনুগ্রহ করে একজন সরবরাহকারী নির্বাচন করুন"],
        "pu.vendor_not_found" => ["供应商不存在", "Supplier not found", "Fornecedor não encontrado", "Fournisseur introuvable", "سپلائر موجود نہیں", "সরবরাহকারী পাওয়া যায়নি"],
        "pu.material_not_found" => ["物料不存在", "Material not found", "Material não encontrado", "Matériau introuvable", "مٹیریل موجود نہیں", "উপাদান পাওয়া যায়নি"],
        "pu.receive_exceeds" => ["收货数量超过订单未收数量", "Received quantity exceeds the outstanding order quantity", "A quantidade recebida excede a quantidade pendente do pedido", "La quantité reçue dépasse la quantité restante de la commande", "موصولہ مقدار آرڈر کی باقی مقدار سے زیادہ ہے", "গৃহীত পরিমাণ আদেশের অবশিষ্ট পরিমাণের চেয়ে বেশি"],
        "pu.receive_nothing" => ["请填写本次收货数量", "Please enter the quantity to receive", "Informe a quantidade a receber", "Veuillez saisir la quantité à recevoir", "براہ کرم وصول کی جانے والی مقدار درج کریں", "অনুগ্রহ করে গ্রহণের পরিমাণ লিখুন"],
        "wm.warehouse_required" => ["请选择仓库", "Please select a warehouse", "Selecione um armazém", "Veuillez sélectionner un entrepôt", "براہ کرم گودام منتخب کریں", "অনুগ্রহ করে একটি গুদাম নির্বাচন করুন"],
        "wm.warehouse_not_found" => ["仓库不存在", "Warehouse not found", "Armazém não encontrado", "Entrepôt introuvable", "گودام موجود نہیں", "গুদাম পাওয়া যায়নি"],
        "wm.issue_not_found" => ["销售出库单不存在", "Sales issue not found", "Expedição de venda não encontrada", "Bon de sortie de vente introuvable", "فروخت کا اخراجی دستاویز موجود نہیں", "বিক্রয় ইস্যু পাওয়া যায়নি"],
        "wm.issue_locked" => ["当前状态的销售出库单不可修改或删除", "Sales issue cannot be modified or deleted in its current status", "A expedição não pode ser alterada nem excluída no estado atual", "Le bon de sortie ne peut être modifié ni supprimé dans son état actuel", "موجودہ حالت میں اخراجی دستاویز تبدیل یا حذف نہیں کی جا سکتی", "বর্তমান অবস্থায় বিক্রয় ইস্যু পরিবর্তন বা মুছে ফেলা যাবে না"],
        "wm.invalid_status" => ["当前状态不允许该操作", "This operation is not allowed in the current status", "Operação não permitida no estado atual", "Opération non autorisée dans l'état actuel", "موجودہ حالت میں یہ عمل جائز نہیں", "বর্তমান অবস্থায় এই কাজটি অনুমোদিত নয়"],
        "wm.lines_required" => ["请至少添加一行出库明细", "Please add at least one issue line", "Adicione pelo menos uma linha de expedição", "Veuillez ajouter au moins une ligne de sortie", "براہ کرم کم از کم ایک اخراجی لائن شامل کریں", "অনুগ্রহ করে কমপক্ষে একটি ইস্যু লাইন যোগ করুন"],
        "wm.line_invalid" => ["明细行的物料或数量不合法", "A line has an invalid material or quantity", "Uma linha possui material ou quantidade inválida", "Une ligne contient un matériau ou une quantité invalide", "کسی لائن کا مٹیریل یا مقدار غلط ہے", "কোনো লাইনের উপাদান বা পরিমাণ অবৈধ"],
        "wm.client_required" => ["请选择客户", "Please select a customer", "Selecione um cliente", "Veuillez sélectionner un client", "براہ کرم گاہک منتخب کریں", "অনুগ্রহ করে একজন গ্রাহক নির্বাচন করুন"],
        "wm.client_not_found" => ["客户不存在", "Customer not found", "Cliente não encontrado", "Client introuvable", "گاہک موجود نہیں", "গ্রাহক পাওয়া যায়নি"],
        "wm.material_not_found" => ["物料不存在", "Material not found", "Material não encontrado", "Matériau introuvable", "مٹیریل موجود نہیں", "উপাদান পাওয়া যায়নি"],
        "wm.stock_insufficient" => ["库存不足", "Insufficient stock", "Estoque insuficiente", "Stock insuffisant", "اسٹاک ناکافی ہے", "স্টক অপর্যাপ্ত"],
        "prd.wo_not_found" => ["生产工单不存在", "Work order not found", "Ordem de produção não encontrada", "Ordre de fabrication introuvable", "پیداواری ورک آرڈر موجود نہیں", "কর্ম আদেশ পাওয়া যায়নি"],
        "prd.invalid_status" => ["当前状态不允许该操作", "This operation is not allowed in the current status", "Operação não permitida no estado atual", "Opération non autorisée dans l'état actuel", "موجودہ حالت میں یہ عمل جائز نہیں", "বর্তমান অবস্থায় এই কাজটি অনুমোদিত নয়"],
        "prd.wo_locked" => ["当前状态的工单不可修改或删除", "Work order cannot be modified or deleted in its current status", "A ordem não pode ser alterada nem excluída no estado atual", "L'ordre ne peut être modifié ni supprimé dans son état actuel", "موجودہ حالت میں ورک آرڈر تبدیل یا حذف نہیں کیا جا سکتا", "বর্তমান অবস্থায় কর্ম আদেশ পরিবর্তন বা মুছে ফেলা যাবে না"],
        "prd.material_required" => ["请选择生产物料", "Please select a material", "Selecione um material", "Veuillez sélectionner un matériau", "براہ کرم مٹیریل منتخب کریں", "অনুগ্রহ করে একটি উপাদান নির্বাচন করুন"],
        "prd.material_not_found" => ["物料不存在", "Material not found", "Material não encontrado", "Matériau introuvable", "مٹیریل موجود نہیں", "উপাদান পাওয়া যায়নি"],
        "prd.qty_invalid" => ["数量不合法：计划数量必须大于 0，完工数量与报废数量之和不能超过计划数量", "Invalid quantity: planned quantity must be positive and completed plus scrapped must not exceed planned", "Quantidade inválida: a quantidade planejada deve ser positiva e concluída mais refugada não pode exceder a planejada", "Quantité invalide : la quantité planifiée doit être positive et terminée plus rebutée ne doit pas dépasser la quantité planifiée", "مقدار غلط: منصوبہ بند مقدار مثبت ہونی چاہیے اور مکمل شدہ و ضائع شدہ کی مجموعی مقدار منصوبہ بند سے زیادہ نہیں ہو سکتی", "পরিমাণ অবৈধ: পরিকল্পিত পরিমাণ ধনাত্মক হতে হবে এবং সম্পন্ন ও বাতিলের যোগফল পরিকল্পিতের বেশি হতে পারবে না"],
        "sys.i18n_required" => ["命名空间、词条键、语言与文本均不能为空", "Namespace, entry key, locale and text are required", "Namespace, chave, idioma e texto são obrigatórios", "Espace de noms, clé, langue et texte sont obligatoires", "نام اسپیس، کلید، زبان اور متن لازمی ہیں", "নেমস্পেস, কী, ভাষা ও পাঠ্য আবশ্যক"],
        "sys.i18n_too_long" => ["词条文本不能超过 500 个字符", "Entry text must not exceed 500 characters", "O texto não pode exceder 500 caracteres", "Le texte ne peut pas dépasser 500 caractères", "متن 500 حروف سے زیادہ نہیں ہو سکتا", "পাঠ্য ৫০০ অক্ষরের বেশি হতে পারবে না"],
        "sys.i18n_bad_locale" => ["不支持的语言代码", "Unsupported locale code", "Código de idioma não suportado", "Code de langue non pris en charge", "غیر معاون زبان کا کوڈ", "অসমর্থিত ভাষা কোড"],
        "sys.i18n_bad_namespace" => ["命名空间只能包含小写字母、数字和下划线", "Namespace may only contain lowercase letters, digits and underscores", "O namespace só pode conter letras minúsculas, dígitos e sublinhados", "L'espace de noms ne peut contenir que des minuscules, chiffres et soulignés", "نام اسپیس میں صرف چھوٹے حروف، ہندسے اور انڈر سکور ہو سکتے ہیں", "নেমস্পেসে শুধু ছোট হাতের অক্ষর, সংখ্যা ও আন্ডারস্কোর থাকতে পারে"],
        "auth.lang_updated" => ["语言偏好已保存", "Language preference saved", "Preferência de idioma salva", "Préférence de langue enregistrée", "زبان کی ترجیح محفوظ ہو گئی", "ভাষার পছন্দ সংরক্ষিত হয়েছে"],
        "auth.too_many_attempts" => ["登录失败次数过多，账号已临时锁定，请 5 分钟后再试", "Too many failed attempts; account temporarily locked. Try again in 5 minutes", "Muitas tentativas falhas; conta temporariamente bloqueada. Tente novamente em 5 minutos", "Trop de tentatives échouées ; compte temporairement verrouillé. Réessayez dans 5 minutes", "بہت زیادہ ناکام کوششیں؛ اکاؤنٹ عارضی طور پر مقفل ہے۔ 5 منٹ بعد دوبارہ کوشش کریں", "অনেকবার ব্যর্থ চেষ্টা; অ্যাকাউন্ট সাময়িকভাবে লক করা হয়েছে। ৫ মিনিট পরে আবার চেষ্টা করুন"],
        "sys.dict_required" => ["字典名称与字典类型不能为空", "Dictionary name and type are required", "Nome e tipo do dicionário são obrigatórios", "Le nom et le type du dictionnaire sont obligatoires", "ڈکشنری کا نام اور قسم لازمی ہیں", "অভিধানের নাম ও ধরন আবশ্যক"],
        "sys.dict_dup" => ["字典类型已存在", "Dictionary type already exists", "Tipo de dicionário já existe", "Type de dictionnaire déjà utilisé", "ڈکشنری کی قسم پہلے سے موجود ہے", "অভিধানের ধরন ইতিমধ্যে বিদ্যমান"],
        "sys.dict_not_found" => ["字典类型不存在", "Dictionary type not found", "Tipo de dicionário não encontrado", "Type de dictionnaire introuvable", "ڈکشنری کی قسم موجود نہیں", "অভিধানের ধরন পাওয়া যায়নি"],
        "sys.dict_in_use" => ["该字典类型下存在字典数据，不能删除", "Dictionary has data items and cannot be deleted", "O dicionário possui itens e não pode ser excluído", "Le dictionnaire contient des éléments et ne peut pas être supprimé", "اس ڈکشنری میں ڈیٹا موجود ہے، حذف نہیں ہو سکتی", "এই অভিধানে ডেটা রয়েছে, মুছে ফেলা যাবে না"],
        "sys.dict_data_required" => ["字典标签、字典键值与字典类型不能为空", "Dictionary label, value and type are required", "Rótulo, valor e tipo do item são obrigatórios", "Libellé, valeur et type de l'élément sont obligatoires", "ڈکشنری لیبل، ویلیو اور قسم لازمی ہیں", "অভিধানের লেবেল, মান ও ধরন আবশ্যক"],
        "sys.dict_data_not_found" => ["字典数据不存在", "Dictionary item not found", "Item de dicionário não encontrado", "Élément de dictionnaire introuvable", "ڈکشنری ڈیٹا موجود نہیں", "অভিধানের ডেটা পাওয়া যায়নি"],
        "sys.config_required" => ["参数名称与参数键不能为空", "Parameter name and key are required", "Nome e chave do parâmetro são obrigatórios", "Nom et clé du paramètre sont obligatoires", "پیرامیٹر کا نام اور کلید لازمی ہیں", "প্যারামিটারের নাম ও কী আবশ্যক"],
        "sys.config_key_dup" => ["参数键已存在", "Parameter key already exists", "Chave de parâmetro já existe", "Clé de paramètre déjà utilisée", "پیرامیٹر کی کلید پہلے سے موجود ہے", "প্যারামিটারের কী ইতিমধ্যে বিদ্যমান"],
        "sys.config_not_found" => ["参数不存在", "Parameter not found", "Parâmetro não encontrado", "Paramètre introuvable", "پیرامیٹر موجود نہیں", "প্যারামিটার পাওয়া যায়নি"],
        "pu.req_not_found" => ["采购申请不存在", "Purchase requisition not found", "Requisição de compra não encontrada", "Demande d'achat introuvable", "خریداری کی درخواست موجود نہیں", "ক্রয় অনুরোধ পাওয়া যায়নি"],
        "pu.req_locked" => ["当前状态的采购申请不可修改或删除", "Purchase requisition cannot be modified or deleted in its current status", "A requisição não pode ser alterada nem excluída no estado atual", "La demande ne peut être modifiée ni supprimée dans son état actuel", "موجودہ حالت میں خریداری کی درخواست تبدیل یا حذف نہیں کی جا سکتی", "বর্তমান অবস্থায় ক্রয় অনুরোধ পরিবর্তন বা মুছে ফেলা যাবে না"],
        "pu.req_invalid_status" => ["当前状态不允许该操作", "This operation is not allowed in the current status", "Operação não permitida no estado atual", "Opération non autorisée dans l'état actuel", "موجودہ حالت میں یہ عمل جائز نہیں", "বর্তমান অবস্থায় এই কাজটি অনুমোদিত নয়"],
        "pu.req_lines_required" => ["请至少添加一行申请明细", "Please add at least one requisition line", "Adicione pelo menos uma linha", "Veuillez ajouter au moins une ligne", "براہ کرم کم از کم ایک لائن شامل کریں", "অনুগ্রহ করে কমপক্ষে একটি লাইন যোগ করুন"],
        "pu.req_line_invalid" => ["明细行的物料或申请数量不合法", "A line has an invalid material or quantity", "Uma linha possui material ou quantidade inválida", "Une ligne contient un matériau ou une quantité invalide", "کسی لائن کا مٹیریل یا مقدار غلط ہے", "কোনো লাইনের উপাদান বা পরিমাণ অবৈধ"],
        "pu.req_approve_invalid" => ["批准数量不合法（需在 0 与申请数量之间）", "Invalid approved quantity (must be between 0 and applied quantity)", "Quantidade aprovada inválida", "Quantité approuvée invalide", "منظور شدہ مقدار غلط ہے", "অনুমোদিত পরিমাণ অবৈধ"],
        "pu.req_nothing_approved" => ["至少需要一行批准数量大于 0", "At least one line must have an approved quantity greater than 0", "Pelo menos uma linha precisa ter quantidade aprovada maior que zero", "Au moins une ligne doit avoir une quantité approuvée supérieure à 0", "کم از کم ایک لائن کی منظور شدہ مقدار صفر سے زیادہ ہونی چاہیے", "কমপক্ষে একটি লাইনের অনুমোদিত পরিমাণ শূন্যের বেশি হতে হবে"],
        "bill.not_found" => ["记录不存在", "Record not found", "Registro não encontrado", "Enregistrement introuvable", "ریکارڈ موجود نہیں", "রেকর্ড পাওয়া যায়নি"],
        "bill.locked" => ["当前状态不可修改或删除", "Cannot modify or delete in the current status", "Não é possível alterar nem excluir no estado atual", "Impossible de modifier ou supprimer dans l'état actuel", "موجودہ حالت میں ترمیم یا حذف ممکن نہیں", "বর্তমান অবস্থায় পরিবর্তন বা মুছে ফেলা যাবে না"],
        "bill.invalid_status" => ["当前状态不允许该操作", "This operation is not allowed in the current status", "Operação não permitida no estado atual", "Opération non autorisée dans l'état actuel", "موجودہ حالت میں یہ عمل جائز نہیں", "বর্তমান অবস্থায় এই কাজটি অনুমোদিত নয়"],
        "bill.lines_required" => ["请至少添加一行明细", "Please add at least one line", "Adicione pelo menos uma linha", "Veuillez ajouter au moins une ligne", "براہ کرم کم از کم ایک لائن شامل کریں", "অনুগ্রহ করে কমপক্ষে একটি লাইন যোগ করুন"],
        "bill.line_invalid" => ["明细行数据不合法（物料、数量或单价）", "Invalid line (material, quantity or price)", "Linha inválida (material, quantidade ou preço)", "Ligne invalide (matériau, quantité ou prix)", "غلط لائن (مٹیریل، مقدار یا قیمت)", "অবৈধ লাইন (উপাদান, পরিমাণ বা মূল্য)"],
        "bill.required" => ["必填字段缺失或格式不正确", "A required field is missing or invalid", "Campo obrigatório ausente ou inválido", "Un champ obligatoire est manquant ou invalide", "لازمی فیلڈ غائب یا غلط ہے", "আবশ্যক ক্ষেত্র অনুপস্থিত বা অবৈধ"],
        "bill.lookup_invalid" => ["关联的主数据不存在", "Referenced master data not found", "Dados mestres referenciados não encontrados", "Données de référence introuvables", "متعلقہ ماسٹر ڈیٹا موجود نہیں", "সম্পর্কিত মাস্টার ডেটা পাওয়া যায়নি"],
        "fin.period_has_draft" => ["该期间存在未过账凭证，不能关账", "The period has unposted vouchers and cannot be closed", "O período possui comprovantes não lançados e não pode ser fechado", "La période contient des écritures non comptabilisées et ne peut pas être clôturée", "اس مدت میں غیر پوسٹ شدہ واؤچرز موجود ہیں، بند نہیں کیا جا سکتا", "এই সময়কালে পোস্ট না করা ভাউচার রয়েছে, বন্ধ করা যাবে না"],
        "bill.duplicate" => ["数据已存在（违反唯一约束）", "Record already exists (unique constraint violated)", "Registro já existe (restrição única violada)", "L'enregistrement existe déjà (contrainte d'unicité)", "ریکارڈ پہلے سے موجود ہے (منفرد پابندی)", "রেকর্ড ইতিমধ্যে বিদ্যমান (অনন্য সীমাবদ্ধতা)"],
        "integration.url_blocked" => ["回调地址不合法或指向内网/回环地址，已拒绝", "Webhook URL is invalid or points to a private/loopback address and was rejected", "URL de webhook inválido ou aponta para endereço privado/loopback; rejeitado", "URL de webhook invalide ou pointant vers une adresse privée/boucle locale ; rejetée", "ویب ہک URL غلط ہے یا نجی/لوپ بیک پتہ ہے، مسترد", "ওয়েবহুক URL অবৈধ বা ব্যক্তিগত/লুপব্যাক ঠিকানায় নির্দেশ করে, প্রত্যাখ্যাত"],
        "rpt.invalid_sql" => ["报表 SQL 只允许单条 SELECT / WITH 查询", "Report SQL allows only a single SELECT / WITH query", "O SQL do relatório permite apenas uma consulta SELECT / WITH única", "Le SQL du rapport n'autorise qu'une seule requête SELECT / WITH", "رپورٹ SQL صرف ایک SELECT / WITH استفسار کی اجازت دیتا ہے", "রিপোর্ট SQL শুধুমাত্র একটি SELECT / WITH কোয়েরি অনুমোদন করে"],
        "fin.invoice_not_found" => ["发票不存在", "Invoice not found", "Nota fiscal não encontrada", "Facture introuvable", "انوائس موجود نہیں", "চালান পাওয়া যায়নি"],
        "fin.settle_exceeds" => ["核销金额超过发票未核销余额", "Settlement amount exceeds the invoice's outstanding balance", "O valor da liquidação excede o saldo em aberto da fatura", "Le montant du règlement dépasse le solde impayé de la facture", "تصفیہ رقم انوائس کے باقی بیلنس سے زیادہ ہے", "নিষ্পত্তির পরিমাণ চালানের অবশিষ্ট ব্যালেন্সের বেশি"],
        "fin.receipt_direction_mismatch" => ["收付款单方向与发票方向不一致", "Receipt direction does not match the invoice direction", "A direção do recibo não corresponde à direção da fatura", "Le sens du reçu ne correspond pas à celui de la facture", "رسید کی سمت انوائس کی سمت سے مطابقت نہیں رکھتی", "রসিদের দিক চালানের দিকের সাথে মেলে না"],
        "fin.receipt_insufficient" => ["收付款单可核销余额不足", "Receipt has an insufficient unsettled balance", "O recibo não possui saldo suficiente para liquidação", "Le reçu n'a pas un solde suffisant à régler", "رسید کا غیر تصفیہ شدہ بیلنس ناکافی ہے", "রসিদের অবশিষ্ট ব্যালেন্স অপর্যাপ্ত"],
        "fin.no_planned_depreciation" => ["该期间没有待过账的折旧计划", "There is no planned depreciation to post for this period", "Não há depreciação planejada para lançar neste período", "Aucun amortissement planifié à comptabiliser pour cette période", "اس مدت میں کوئی منصوبہ شدہ فرسودگی پوسٹ کرنے کو نہیں", "এই সময়ের জন্য পোস্ট করার মতো পরিকল্পিত অবচয় নেই"],
        "prd.bom_not_found" => ["未找到该物料的可用 BOM", "No effective BOM found for this material", "Nenhuma BOM ativa encontrada para este material", "Aucune nomenclature (BOM) active trouvée pour ce matériau", "اس مواد کے لیے کوئی فعال BOM نہیں ملا", "এই উপাদানের জন্য কোনো সক্রিয় BOM পাওয়া যায়নি"],
        "wm.sn_rule_missing" => ["未找到可用的序列号规则", "No active serial number rule found", "Nenhuma regra de número de série ativa encontrada", "Aucune règle de numéro de série active trouvée", "کوئی فعال سیریل نمبر قاعدہ نہیں ملا", "কোনো সক্রিয় সিরিয়াল নম্বর নিয়ম পাওয়া যায়নি"],
        "wm.code_exists" => ["编码已存在", "Code already exists", "Código já existe", "Code déjà utilisé", "کوڈ پہلے سے موجود ہے", "কোড ইতিমধ্যে বিদ্যমান"],
        "wm.warehouse_has_area" => ["仓库下存在关联库区，无法删除", "Warehouse has storage areas and cannot be deleted", "O armazém possui áreas de armazenamento e não pode ser excluído", "L'entrepôt possède des zones et ne peut être supprimé", "گودام میں اسٹوریج ایریا موجود ہیں، حذف نہیں ہو سکتا", "গুদামে স্টোরেজ এরিয়া রয়েছে, মুছে ফেলা যাবে না"],
        "wm.warehouse_has_enabled_area" => ["该仓库下存在启用的库区，无法停用", "Warehouse has enabled areas and cannot be disabled", "O armazém possui áreas ativas e não pode ser desativado", "L'entrepôt possède des zones actives et ne peut être désactivé", "گودام میں فعال ایریا موجود ہیں، غیر فعال نہیں کیا جا سکتا", "গুদামে সক্রিয় এরিয়া থাকায় নিষ্ক্রিয় করা যাবে না"],
        "wm.warehouse_disabled" => ["所属仓库未启用", "Warehouse is disabled", "Armazém desativado", "Entrepôt désactivé", "گودام غیر فعال ہے", "গুদাম নিষ্ক্রিয়"],
        "wm.area_has_location" => ["库区下存在关联库位，无法操作", "Area has storage locations", "A área possui locais de armazenamento", "La zone possède des emplacements", "ایریا میں لوکیشن موجود ہیں", "এরিয়ায় স্টোরেজ লোকেশন রয়েছে"],
        "wm.area_has_enabled_location" => ["该库区下存在启用的库位，无法停用", "Area has enabled locations and cannot be disabled", "A área possui locais ativos e não pode ser desativada", "La zone possède des emplacements actifs et ne peut être désactivée", "ایریا میں فعال لوکیشن موجود ہیں، غیر فعال نہیں کیا جا سکتا", "এরিয়ায় সক্রিয় লোকেশন থাকায় নিষ্ক্রিয় করা যাবে না"],
        "wm.area_has_stock" => ["库区下存在关联库存记录，无法删除", "Area has stock records", "A área possui registros de estoque", "La zone possède des stocks", "ایریا میں اسٹاک ریکارڈ موجود ہیں", "এরিয়ায় স্টক রেকর্ড রয়েছে"],
        "wm.area_disabled" => ["所属库区未启用", "Storage area is disabled", "Área de armazenamento desativada", "Zone de stockage désactivée", "اسٹوریج ایریا غیر فعال ہے", "স্টোরেজ এরিয়া নিষ্ক্রিয়"],
        "wm.location_has_stock" => ["库位存在库存记录，无法操作", "Location has stock records", "O local possui registros de estoque", "L'emplacement possède des stocks", "لوکیشن میں اسٹاک ریکارڈ موجود ہیں", "লোকেশনে স্টক রেকর্ড রয়েছে"],
        "wm.batch_range_invalid" => ["批量生成范围不合法", "Invalid batch generation range", "Faixa de geração em lote inválida", "Plage de génération groupée invalide", "بیچ تخلیق کی حد غلط ہے", "ব্যাচ তৈরি পরিসীমা অবৈধ"],
        "wm.area_no_location_mgmt" => ["库区未开启库位管理", "Location management is not enabled for the area", "A área não tem gestão de locais ativada", "La gestion des emplacements n'est pas activée", "ایریا میں لوکیشن مینجمنٹ فعال نہیں", "এরিয়ায় লোকেশন ব্যবস্থাপনা সক্রিয় নয়"],
        "wm.flow_required" => ["请先选择审批流程", "Please select an approval flow", "Selecione um fluxo de aprovação", "Veuillez sélectionner un flux d'approbation", "براہ کرم منظوری کا فلو منتخب کریں", "অনুগ্রহ করে অনুমোদন ফ্লো নির্বাচন করুন"],
        "wm.not_receivable" => ["当前状态不允许收货或终止剩余承诺", "Current status does not allow receiving or closing remainder", "O estado atual não permite receber nem encerrar o saldo", "L'état actuel ne permet ni réception ni clôture du reste", "موجودہ حالت میں وصولی یا بقیہ بند کرنا جائز نہیں", "বর্তমান অবস্থায় গ্রহণ বা অবশিষ্ট বন্ধ করা যাবে না"],
        "wm.no_remainder" => ["没有可收货或可终止的余量", "No remaining quantity available", "Não há quantidade restante disponível", "Aucune quantité restante disponible", "کوئی باقی مقدار دستیاب نہیں", "কোনো অবশিষ্ট পরিমাণ নেই"],
        "wm.reason_required" => ["请填写原因（最多255字）", "Please enter a reason (max 255 characters)", "Informe um motivo (máx. 255 caracteres)", "Veuillez saisir un motif (255 caractères max)", "براہ کرم وجہ درج کریں (زیادہ سے زیادہ 255 حروف)", "অনুগ্রহ করে কারণ লিখুন (সর্বোচ্চ ২৫৫ অক্ষর)"],
        "wm.receipt_pending" => ["仍有关联收货单在办理，请处理后再操作", "There is a pending receipt; please complete it first", "Há um recebimento pendente; conclua-o primeiro", "Un bon de réception est en cours; terminez-le d'abord", "متعلقہ وصولی دستاویز زیر عمل ہے، پہلے اسے مکمل کریں", "একটি গ্রহণ দাখিলাধীন আছে, আগে সেটি সম্পন্ন করুন"],
        "wm.qty_invalid" => ["数量不合法", "Invalid quantity", "Quantidade inválida", "Quantité invalide", "مقدار غلط ہے", "পরিমাণ অবৈধ"],
        "wm.sn_immutable" => ["正式SN号码、物料、批次、库存、来源及状态等事实不可直接修改，请通过业务单据处理", "Formal SN identity facts cannot be modified directly; use business documents", "Os dados oficiais do SN não podem ser alterados diretamente; use documentos de negócio", "Les données officielles du N° de série ne peuvent être modifiées directement ; utilisez les documents métier", "رسمی SN کی معلومات براہ راست تبدیل نہیں کی جا سکتیں، کاروباری دستاویزات استعمال کریں", "আনুষ্ঠানিক SN তথ্য সরাসরি পরিবর্তন করা যাবে না, ব্যবসায়িক ডকুমেন্ট ব্যবহার করুন"],
        "wm.sn_delete_forbidden" => ["正式SN不可删除或回收，请通过业务单据作废或报废并保留追溯身份", "Formal SN cannot be deleted or recycled; scrap it via business documents", "O SN oficial não pode ser excluído nem reciclado; sucateie-o via documentos", "Le N° de série officiel ne peut être supprimé ni recyclé ; mettez-le au rebut via les documents", "رسمی SN حذف یا دوبارہ استعمال نہیں ہو سکتا، دستاویزات کے ذریعے اسقاط کریں", "আনুষ্ঠানিক SN মুছে ফেলা বা পুনর্ব্যবহার করা যাবে না, ডকুমেন্টের মাধ্যমে বাতিল করুন"],
        "wm.sn_manual_op" => ["不支持直接维护SN库存或状态，请通过收货、入库、出库或调拨等业务单据过账", "SN stock and status can only change via business documents", "Estoque e status do SN só mudam via documentos de negócio", "Le stock et le statut du N° de série ne changent que via les documents métier", "SN اسٹاک اور حالت صرف کاروباری دستاویزات سے تبدیل ہوتی ہے", "SN স্টক ও অবস্থা শুধুমাত্র ব্যবসায়িক ডকুমেন্টের মাধ্যমে পরিবর্তিত হয়"],
        "wm.strategy_invalid" => ["不支持的策略类型", "Unsupported strategy type", "Tipo de estratégia não suportado", "Type de stratégie non pris en charge", "غیر معاون حکمت عملی", "অসমর্থিত কৌশল প্রকার"],
        "wm.putaway_required" => ["上架物料、仓库及正数量不能为空", "Material, warehouse and a positive quantity are required", "Material, armazém e quantidade positiva são obrigatórios", "Matériau, entrepôt et quantité positive obligatoires", "مٹیریل، گودام اور مثبت مقدار ضروری ہیں", "উপাদান, গুদাম ও ধনাত্মক পরিমাণ আবশ্যক"],
        "wm.putaway_no_rule" => ["未找到匹配的上架策略规则", "No matching putaway rule found", "Nenhuma regra de armazenamento correspondente", "Aucune règle de rangement correspondante", "کوئی موزوں پٹ اوے قاعدہ نہیں ملا", "উপযুক্ত পুটঅ্যাওয়ে নিয়ম পাওয়া যায়নি"],
        "wm.putaway_no_candidate" => ["没有启用且未冻结的候选库位", "No enabled, unfrozen candidate location", "Nenhum local candidato ativo e desbloqueado", "Aucun emplacement candidat actif et non gelé", "کوئی فعال اور غیر منجمد امیدوار لوکیشن نہیں", "সক্রিয় ও আনফ্রোজেন প্রার্থী লোকেশন নেই"],
        "wm.putaway_quarantine" => ["退料隔离库位须通过专用质量处置办理", "Quarantine locations require dedicated quality disposition", "Locais de quarentena exigem disposição de qualidade", "Les emplacements en quarantaine exigent un traitement qualité dédié", "قرنطینہ لوکیشن کے لیے مخصوص کوالٹی عمل درکار ہے", "কোয়ারেন্টিন লোকেশনের জন্য বিশেষ গুণমান প্রক্রিয়া প্রয়োজন"],
        "wm.putaway_category_mismatch" => ["库位物料类别不匹配", "Location material category does not match", "Categoria do material não corresponde ao local", "La catégorie du matériau ne correspond pas à l'emplacement", "لوکیشن کی مٹیریل کیٹیگری مماثل نہیں", "লোকেশনের উপাদান শ্রেণি মেলে না"],
        "wm.putaway_batch_required" => ["批次管理物料必须指定真实批次", "Batch-managed material requires a real batch", "Material com lote exige um lote real", "Un matériau géré par lot exige un lot réel", "بیچ کے زیر انتظام مٹیریل کے لیے اصل بیچ ضروری ہے", "ব্যাচ-ব্যবস্থাপিত উপাদানের জন্য প্রকৃত ব্যাচ প্রয়োজন"],
        "wm.putaway_mixing" => ["库位禁止不同物料混放", "Location does not allow mixing different materials", "O local não permite misturar materiais", "L'emplacement n'autorise pas le mélange de matériaux", "لوکیشن مختلف مٹیریل مکس کرنے کی اجازت نہیں دیتی", "লোকেশন বিভিন্ন উপাদান মেশানো অনুমোদন করে না"],
        "wm.putaway_batch_mixing" => ["库位或物料禁止不同批次混放", "Location or material does not allow mixing batches", "O local ou material não permite misturar lotes", "L'emplacement ou le matériau n'autorise pas le mélange de lots", "لوکیشن یا مٹیریل مختلف بیچ مکس کرنے کی اجازت نہیں دیتا", "লোকেশন বা উপাদান বিভিন্ন ব্যাচ মেশানো অনুমোদন করে না"],
        "wm.putaway_measure_unknown" => ["库位载重/容积或物料重量/体积未知", "Location capacity or material weight/volume is unknown", "Capacidade do local ou peso/volume do material desconhecido", "Capacité de l'emplacement ou poids/volume du matériau inconnu", "لوکیشن گنجائش یا مٹیریل وزن/حجم نامعلوم ہے", "লোকেশন ধারণক্ষমতা বা উপাদানের ওজন/আয়তন অজানা"],
        "wm.putaway_weight_insufficient" => ["库位剩余载重不足，请减少数量或选择其他库位", "Insufficient remaining weight capacity", "Capacidade de peso restante insuficiente", "Capacité de poids restante insuffisante", "لوکیشن کا باقی وزن ناکافی ہے", "অবশিষ্ট ওজন ধারণক্ষমতা অপর্যাপ্ত"],
        "wm.putaway_volume_insufficient" => ["库位剩余容积不足，请减少数量或选择其他库位", "Insufficient remaining volume capacity", "Capacidade de volume restante insuficiente", "Capacité de volume restante insuffisante", "لوکیشن کا باقی حجم ناکافی ہے", "অবশিষ্ট আয়তন ধারণক্ষমতা অপর্যাপ্ত"],
        "wm.barcode_identity_taken" => ["该序列号已绑定有效条码，不可重复绑定", "This SN is already bound to an active barcode", "Este SN já está vinculado a um código de barras ativo", "Ce N° de série est déjà lié à un code-barres actif", "یہ SN پہلے سے فعال بارکوڈ سے منسلک ہے", "এই SN ইতিমধ্যে একটি সক্রিয় বারকোডের সাথে যুক্ত"],
        "wm.no_stock_to_count" => ["所选仓库或库区没有可盘库存", "No countable stock in the selected warehouse or area", "Não há estoque contável no armazém ou área selecionada", "Aucun stock à inventorier dans l'entrepôt ou la zone sélectionné", "منتخب گودام یا ایریا میں گنتی کے قابل اسٹاک نہیں", "নির্বাচিত গুদাম বা এরিয়ায় গণনাযোগ্য স্টক নেই"],
        "wm.recount_required" => ["存在待复盘原行，请完成复盘并重新录入实盘数", "Conflicted lines require recount before posting", "Linhas pendentes exigem recontagem antes do lançamento", "Des lignes en conflit nécessitent un recomptage avant validation", "متاثرہ لائنیں دوبارہ گنتی کی متقاضی ہیں، پہلے انہیں مکمل کریں", "দ্বন্দ্বপূর্ণ লাইন পুনর্গণনা প্রয়োজন"],
        "wm.uncounted_lines" => ["存在未录入实盘数的盘点行，禁止过账", "Some count lines have no actual quantity", "Há linhas sem quantidade real informada", "Certaines lignes n'ont pas de quantité réelle", "کچھ لائنوں میں اصل مقدار درج نہیں، پوسٹنگ ممنوع ہے", "কিছু লাইনে প্রকৃত পরিমাণ নেই, পোস্টিং নিষিদ্ধ"],
        "wm.stocktaking_conflict" => ["盘点账面与当前库存不一致，期间存在库存移动，请重新复盘", "Book quantity differs from current stock; recount required", "A quantidade contábil difere do estoque atual; recontagem necessária", "La quantité comptable diffère du stock actuel ; recomptage requis", "کتابی مقدار موجودہ اسٹاک سے مختلف ہے، دوبارہ گنتی کریں", "হিসাবি পরিমাণ বর্তমান স্টকের সাথে মেলে না, পুনর্গণনা করুন"],
        "wm.stocktaking_reserved_hold" => ["实盘数量低于当前预留数量，请先核对预留", "Actual quantity is below reserved quantity", "A quantidade real é inferior à reservada", "La quantité réelle est inférieure à la réservée", "اصل مقدار مخصوص مقدار سے کم ہے، پہلے مخصوص مقدار دیکھیں", "প্রকৃত পরিমাণ সংরক্ষিত পরিমাণের চেয়ে কম"],
        "wm.recount_invalid" => ["复盘行无有效原库存、不属于本计划或已完成过账", "Invalid recount line selection", "Seleção de linha de recontagem inválida", "Sélection de ligne de recomptage invalide", "دوبارہ گنتی کی لائن غلط، اس منصوبے کی نہیں یا پوسٹ ہو چکی ہے", "পুনর্গণনা লাইন নির্বাচন অবৈধ"],
        "wm.alert_already_handled" => ["预警不存在或已处理，请刷新后核对", "Alert not found or already handled", "Alerta não encontrado ou já tratado", "Alerte introuvable ou déjà traitée", "الرٹ موجود نہیں یا حل ہو چکا ہے، ریفریش کریں", "সতর্কতা নেই বা ইতিমধ্যে সমাধান হয়েছে"],
        "wm.return_source_invalid" => ["所选流水不是本租户的有效生产发料", "Selected transaction is not a valid production issue for this tenant", "A transação selecionada não é uma saída de produção válida", "La transaction sélectionnée n'est pas une sortie de production valide", "منتخب ٹرانزیکشن درست پیداواری اجراء نہیں", "নির্বাচিত লেনদেন বৈধ উৎপাদন ইস্যু নয়"],
        "wm.return_source_review" => ["原发料或历史退料来源待核对，当前不可记账", "Source transaction requires review and cannot be posted", "A transação de origem requer revisão e não pode ser lançada", "La transaction source nécessite une vérification et ne peut être validée", "ماخذ ٹرانزیکشن کی جانچ درکار ہے، ابھی درج نہیں ہو سکتی", "উৎস লেনদেন যাচাই প্রয়োজন, এখন পোস্ট করা যাবে না"],
        "wm.return_qty_invalid" => ["退料数量无效或超过可退数量", "Return quantity is invalid or exceeds returnable quantity", "Quantidade de devolução inválida ou excede o devolvível", "Quantité de retour invalide ou supérieure au retournable", "واپسی مقدار غلط یا قابل واپسی سے زیادہ ہے", "ফেরত পরিমাণ অবৈধ বা ফেরতযোগ্য পরিমাণের বেশি"],
        "wm.return_location_invalid" => ["退回库位不存在、已禁用或不符合退料类型要求", "Return location is invalid or does not match the return type", "Local de devolução inválido ou incompatível com o tipo", "Emplacement de retour invalide ou incompatible avec le type", "واپسی لوکیشن غلط یا قسم سے مطابقت نہیں رکھتی", "ফেরত লোকেশন অবৈধ বা প্রকারের সাথে মেলে না"],
        "wm.return_release_invalid" => ["只有已过账且带隔离凭据的不良退料行可以质量放行", "Only posted defect return lines with quarantine evidence can be released", "Apenas linhas de devolução defeituosas com evidência de quarentena podem ser liberadas", "Seules les lignes de retour défectueuses avec preuve de quarantaine peuvent être libérées", "صرف پوسٹ شدہ خراب واپسی لائنیں قرنطینہ ثبوت کے ساتھ رہا ہو سکتی ہیں", "কেবল পোস্টকৃত ত্রুটিপূর্ণ ফেরত লাইন কোয়ারেন্টিন প্রমাণসহ মুক্তি পাবে"],
        "wm.return_mixed_source" => ["同一退料单只能选择同仓、同一领料单的原发料流水", "A return note can only mix transactions from the same issue and warehouse", "Uma devolução só aceita transações da mesma requisição e armazém", "Un retour ne peut mélanger que des transactions de la même sortie et entrepôt", "ایک واپسی دستاویز میں ایک ہی اجراء اور گودام کی ٹرانزیکشنز ہوں", "একটি ফেরত নোটে একই ইস্যু ও গুদামের লেনদেনই থাকবে"],
        "wm.handover_invalid" => ["交接单库位、仓库或物料信息不合法", "Handover warehouse, location or material is invalid", "Armazém, local ou material de entrega inválido", "Entrepôt, emplacement ou matériau de remise invalide", "حوالگی گودام، لوکیشن یا مٹیریل غلط ہے", "হস্তান্তর গুদাম, লোকেশন বা উপাদান অবৈধ"],
        "wm.label_unsupported" => ["不支持该单据类型", "Unsupported document type", "Tipo de documento não suportado", "Type de document non pris en charge", "دستاویز کی قسم غیر معاون", "নথির ধরন অসমর্থিত"],
        "wm.label_not_found" => ["单据不存在或不可读取", "Document not found or not readable", "Documento não encontrado ou ilegível", "Document introuvable ou illisible", "دستاویز موجود نہیں یا پڑھی نہیں جا سکتی", "নথি নেই বা পঠনযোগ্য নয়"],
        "wm.trace_audit_id_invalid" => ["审计运行号无效", "Invalid audit run id", "ID de execução de auditoria inválido", "ID d'exécution d'audit invalide", "آڈٹ رن آئی ڈی غلط ہے", "অডিট রান আইডি অবৈধ"],
        "wm.trace_audit_not_found" => ["当前租户审计记录不存在", "Audit run not found for this tenant", "Execução de auditoria não encontrada", "Exécution d'audit introuvable", "موجودہ ٹیننٹ میں آڈٹ ریکارڈ موجود نہیں", "এই টেন্যান্টে অডিট রেকর্ড নেই"],
        "wm.trace_audit_mismatch" => ["审计报告摘要不一致", "Audit report digest mismatch", "Resumo do relatório de auditoria divergente", "Empreinte du rapport d'audit incohérente", "آڈٹ رپورٹ کا خلاصہ مماثل نہیں", "অডিট রিপোর্ট ডাইজেস্ট মেলে না"],
        "wm.audit_material_invalid" => ["当前租户物料不存在", "Material not found for this tenant", "Material não encontrado para este inquilino", "Matériau introuvable pour ce locataire", "موجودہ ٹیننٹ میں مٹیریل موجود نہیں", "এই টেন্যান্টে উপাদান নেই"],
        "wm.audit_scope_invalid" => ["在线审计按物料生成；按原单对账请使用离线完整快照工具", "Online audit runs by material; use offline snapshot tools for document reconciliation", "Auditoria online por material; use ferramentas offline para conciliação por documento", "Audit en ligne par matériau ; utilisez les outils hors ligne pour le rapprochement documentaire", "آن لائن آڈٹ مٹیریل کے حساب سے ہوتا ہے؛ دستاویزی مطابقت کے لیے آف لائن ٹول استعمال کریں", "অনলাইন অডিট উপাদান অনুযায়ী হয়; নথিভিত্তিক মিলের জন্য অফলাইন টুল ব্যবহার করুন"],
        "wm.receive_detail_required" => ["上架确认前请先完善上架明细与库位", "Please provide receipt details with locations before shelf confirmation", "Informe detalhes de recebimento com locais antes da confirmação de armazenamento", "Veuillez fournir les détails de réception avec emplacements avant la confirmation de rangement", "شیلف تصدیق سے پہلے تفصیل اور لوکیشن مکمل کریں", "শেল্ফ নিশ্চিতকরণের আগে লোকেশনসহ বিবরণ দিন"],
        "wm.receive_detail_qty_mismatch" => ["上架明细数量合计与收货数量不一致", "Receipt detail quantities do not match received quantity", "As quantidades dos detalhes não correspondem à quantidade recebida", "Les quantités des détails ne correspondent pas à la quantité reçue", "تفصیل کی مقدار وصولی مقدار سے مماثل نہیں", "বিবরণের পরিমাণ গৃহীত পরিমাণের সাথে মেলে না"],
        "wm.receive_location_invalid" => ["收货/上架库位不存在、已禁用或不属于收货仓库", "Receipt location is invalid, disabled or outside the receiving warehouse", "Local de recebimento inválido, desativado ou fora do armazém", "Emplacement de réception invalide, désactivé ou hors de l'entrepôt", "وصولی/شیلف لوکیشن غلط، غیر فعال یا گودام سے باہر ہے", "গ্রহণ/শেল্ফ লোকেশন অবৈধ, নিষ্ক্রিয় বা গুদামের বাইরে"],
        "wm.receive_iqc_blocked" => ["存在未完成或不合格的来料检验，禁止上架确认", "Incoming inspection is pending or failed; shelf confirmation blocked", "Inspeção de entrada pendente ou reprovada; confirmação bloqueada", "Contrôle à réception en attente ou refusé ; confirmation bloquée", "آنے والا معائنہ زیر التوا یا ناکام ہے، شیلف تصدیق ممنوع", "আগমন পরিদর্শন অসম্পূর্ণ বা ব্যর্থ; শেল্ফ নিশ্চিতকরণ নিষিদ্ধ"],
        "wm.serial_required" => ["序列号管理物料收货必须提供序列号明细", "Serial-managed material receipts require serial details", "Materiais com número de série exigem detalhes de série", "Les matériaux à numéro de série exigent des détails de série", "سیریل کے زیر انتظام مٹیریل کی وصولی میں سیریل تفصیل ضروری ہے", "সিরিয়াল-ব্যবস্থাপিত উপাদানের গ্রহণে সিরিয়াল বিবরণ প্রয়োজন"],
        "wm.sn_not_found" => ["序列号不存在，请先登记正式序列号", "Serial number not found; register the formal SN first", "Número de série não encontrado; registre o SN formal primeiro", "Numéro de série introuvable ; enregistrez d'abord le N° officiel", "سیریل نمبر موجود نہیں، پہلے رسمی SN درج کریں", "সিরিয়াল নম্বর নেই; আগে আনুষ্ঠানিক SN নিবন্ধন করুন"],
        "wm.stocktaking_line_locked" => ["当前盘点状态或行修订不允许修改该行", "Current plan status or line revision does not allow editing this line", "O status do plano ou a revisão da linha não permite edição", "Le statut du plan ou la révision de ligne ne permet pas la modification", "موجودہ منصوبہ حالت یا لائن ریویژن اس لائن کی ترمیم کی اجازت نہیں دیتا", "বর্তমান পরিকল্পনা অবস্থা বা লাইন রিভিশন এই লাইন সম্পাদনার অনুমতি দেয় না"],
        "wm.receive_no_purchase" => ["收货单未关联采购订单，无需回写", "Receipt is not linked to a purchase order; no writeback needed", "O recebimento não está vinculado a um pedido de compra", "La réception n'est liée à aucune commande d'achat", "وصولی دستاویز خریداری آرڈر سے منسلک نہیں، لکھنے کی ضرورت نہیں", "গ্রহণ দাখিল ক্রয় আদেশের সাথে যুক্ত নয়, রাইটব্যাক প্রয়োজন নেই"],
        "wm.batch_invalid" => ["批次登记参数或命令无效", "Invalid batch registration parameters or command", "Parâmetros ou comando de registro de lote inválidos", "Paramètres ou commande d'enregistrement de lot invalides", "بیچ رجسٹریشن کے پیرامیٹرز یا کمانڈ غلط ہیں", "ব্যাচ নিবন্ধন প্যারামিটার বা কমান্ড অবৈধ"],
        "wm.batch_rule_missing" => ["未配置可用的批次编号规则", "No active batch numbering rule configured", "Nenhuma regra de numeração de lote ativa configurada", "Aucune règle active de numérotation de lot configurée", "کوئی فعال بیچ نمبرنگ اصول ترتیب نہیں دیا گیا", "কোনো সক্রিয় ব্যাচ নম্বর নিয়ম কনফিগার করা নেই"],
        "wm.batch_number_conflict" => ["批次号生成冲突，请稍后重试", "Batch code generation conflict, please retry", "Conflito na geração do código de lote, tente novamente", "Conflit de génération du code de lot, veuillez réessayer", "بیچ کوڈ بنانے میں ٹکراؤ، بعد میں دوبارہ کوشش کریں", "ব্যাচ কোড তৈরিতে সংঘর্ষ, পরে আবার চেষ্টা করুন"],
        "wm.batch_locked" => ["已登记批次不可删除，且身份字段与累计数量不可直接修改", "Registered batches cannot be deleted, and identity fields or cumulative quantities cannot be edited directly", "Lotes registrados não podem ser excluídos e campos de identidade ou quantidades acumuladas não podem ser editados", "Les lots enregistrés ne peuvent pas être supprimés et les champs d'identité ou quantités cumulées ne sont pas modifiables", "رجسٹرڈ بیچ حذف نہیں ہو سکتے اور شناختی فیلڈز یا مجموعی مقداریں براہ راست تبدیل نہیں ہو سکتیں", "নিবন্ধিত ব্যাচ মুছে ফেলা যায় না এবং পরিচয় ক্ষেত্র বা সঞ্চিত পরিমাণ সরাসরি সম্পাদন করা যায় না"],
        "wm.batch_status_invalid" => ["批次状态仅允许 ACTIVE、EXPIRED、LOCKED、INACTIVE、CLOSED", "Batch status must be ACTIVE, EXPIRED, LOCKED, INACTIVE or CLOSED", "O status do lote deve ser ACTIVE, EXPIRED, LOCKED, INACTIVE ou CLOSED", "Le statut du lot doit être ACTIVE, EXPIRED, LOCKED, INACTIVE ou CLOSED", "بیچ کی حالت صرف ACTIVE، EXPIRED، LOCKED، INACTIVE یا CLOSED ہو سکتی ہے", "ব্যাচ অবস্থা শুধু ACTIVE, EXPIRED, LOCKED, INACTIVE বা CLOSED হতে পারে"],
        "wm.batch_command_conflict" => ["批次登记命令已用于不同内容，请核对登记来源", "Batch registration command was used for different content", "O comando de registro de lote foi usado para conteúdo diferente", "La commande d'enregistrement de lot a été utilisée pour un contenu différent", "بیچ رجسٹریشن کمانڈ مختلف مواد کے لیے استعمال ہو چکی ہے", "ব্যাচ নিবন্ধন কমান্ড ভিন্ন বিষয়বস্তুর জন্য ব্যবহৃত হয়েছে"],
        "wm.issue_invalid" => ["生产发料单据或明细无效", "Production issue document or line is invalid", "Documento ou linha de emissão de produção inválido", "Document ou ligne d'émission de production invalide", "پروڈکشن ایشو دستاویز یا لائن غلط ہے", "উৎপাদন ইস্যু দাখিল বা সারি অবৈধ"],
        "wm.prod_issue_locked" => ["生产发料单当前状态不允许该操作", "Current production issue status does not allow this operation", "O status atual da emissão de produção não permite esta operação", "Le statut actuel de l'émission de production ne permet pas cette opération", "پروڈکشن ایشو کی موجودہ حالت اس عمل کی اجازت نہیں دیتی", "বর্তমান উৎপাদন ইস্যু অবস্থা এই কাজের অনুমতি দেয় না"],
        "wm.issue_stock_shortage" => ["生产发料库存不足或库存已变化", "Insufficient stock or stock changed during production issue", "Estoque insuficiente ou alterado durante a emissão de produção", "Stock insuffisant ou modifié pendant l'émission de production", "پروڈکشن ایشو کے لیے اسٹاک ناکافی ہے یا تبدیل ہو چکا ہے", "উৎপাদন ইস্যুর জন্য স্টক অপর্যাপ্ত বা পরিবর্তিত হয়েছে"],
        "wm.issue_wo_invalid" => ["生产发料工单或物料需求来源无效", "Production issue work order or material requirement source is invalid", "Ordem de produção ou origem de necessidade de material inválida", "Ordre de fabrication ou source de besoin matière invalide", "پروڈکشن ایشو ورک آرڈر یا مٹیریل ضرورت کا ذریعہ غلط ہے", "উৎপাদন ইস্যু ওয়ার্ক অর্ডার বা উপাদান প্রয়োজন উৎস অবৈধ"],
        "wm.issue_line_required" => ["生产发料单缺少明细或本次领料量无效", "Production issue requires lines with positive current quantity", "A emissão de produção exige linhas com quantidade atual positiva", "L'émission de production exige des lignes avec une quantité actuelle positive", "پروڈکشن ایشو میں لائنیں درکار ہیں یا موجودہ مقدار غلط ہے", "উৎপাদন ইস্যুতে সারি ও ধনাত্মক বর্তমান পরিমাণ প্রয়োজন"],
        "wm.recpt_invalid" => ["生产入库单据或工单来源无效", "Production receipt document or work order source is invalid", "Documento de recebimento de produção ou origem da ordem inválido", "Document de réception de production ou source d'ordre invalide", "پروڈکشن رسید دستاویز یا ورک آرڈر کا ذریعہ غلط ہے", "উৎপাদন গ্রহণ দাখিল বা ওয়ার্ক অর্ডার উৎস অবৈধ"],
        "wm.recpt_locked" => ["生产入库单当前状态不允许该操作", "Current production receipt status does not allow this operation", "O status atual do recebimento de produção não permite esta operação", "Le statut actuel de la réception de production ne permet pas cette opération", "پروڈکشن رسید کی موجودہ حالت اس عمل کی اجازت نہیں دیتی", "বর্তমান উৎপাদন গ্রহণ অবস্থা এই কাজের অনুমতি দেয় না"],
        "wm.recpt_not_ready" => ["生产工单尚未完工或没有可入库数量", "Work order is not completed or has no ready quantity for receipt", "Ordem de produção não concluída ou sem quantidade pronta para recebimento", "Ordre de fabrication non terminé ou sans quantité prête à réceptionner", "ورک آرڈر مکمل نہیں یا رسید کے لیے تیار مقدار نہیں", "ওয়ার্ক অর্ডার সম্পন্ন নয় বা গ্রহণের জন্য প্রস্তুত পরিমাণ নেই"],
        "wm.recpt_quantity_mismatch" => ["生产入库数量必须等于工单本次待入库量", "Production receipt quantity must equal the work order ready quantity", "A quantidade de recebimento deve ser igual à quantidade pronta da ordem", "La quantité reçue doit égaler la quantité prête de l'ordre", "پروڈکشن رسید کی مقدار ورک آرڈر کی تیار مقدار کے برابر ہونی چاہیے", "উৎপাদন গ্রহণের পরিমাণ ওয়ার্ক অর্ডারের প্রস্তুত পরিমাণের সমান হতে হবে"],
        "wm.recpt_strict_manifest" => ["严格追踪产品须通过原 MES 完工清单核验入库", "Strictly tracked products must be received through the original MES completion manifest", "Produtos com rastreamento estrito devem ser recebidos pelo manifesto de conclusão MES original", "Les produits à traçabilité stricte doivent être réceptionnés via le manifeste MES d'origine", "سخت ٹریکنگ والی مصنوعات اصل MES مکمل فہرست کے ذریعے وصول کی جائیں", "কঠোর ট্র্যাকিং পণ্য মূল MES সম্পন্ন তালিকার মাধ্যমে গ্রহণ করতে হবে"],
        "wm.recpt_ordinary_payload" => ["普通生产入库只允许提交原单标识，SN 明细须通过原完工清单入口核对", "Ordinary production receipt accepts only the original receipt identifier; SN details must go through the completion manifest entry", "O recebimento comum aceita apenas o identificador original; detalhes de SN devem usar a entrada do manifesto", "La réception ordinaire n'accepte que l'identifiant d'origine ; les détails SN passent par le manifeste", "عام پروڈکشن رسید صرف اصل شناخت قبول کرتی ہے، SN تفصیل مکمل فہرست کے راستے دیں", "সাধারণ উৎপাদন গ্রহণ শুধু মূল শনাক্তকারী গ্রহণ করে; SN বিবরণ সম্পন্ন তালিকার পথে দিন"],
        "wm.pda_doc_locked" => ["单据当前状态不允许该操作", "Document status does not allow this operation", "O status do documento não permite esta operação", "Le statut du document ne permet pas cette opération", "دستاویز کی موجودہ حالت اس عمل کی اجازت نہیں دیتی", "দাখিলের বর্তমান অবস্থা এই কাজের অনুমতি দেয় না"],
        "wm.pda_line_not_found" => ["明细行不属于当前单据", "Line does not belong to this document", "A linha não pertence a este documento", "La ligne n'appartient pas à ce document", "لائن اس دستاویز سے تعلق نہیں رکھتی", "সারিটি এই দাখিলের অন্তর্গত নয়"],
        "wm.pda_qty_invalid" => ["数量必须大于0且最多保留4位小数", "Quantity must be positive with at most 4 decimals", "A quantidade deve ser positiva com até 4 casas decimais", "La quantité doit être positive avec au plus 4 décimales", "مقدار مثبت اور زیادہ سے زیادہ 4 اعشاری مقامات ہونی چاہیے", "পরিমাণ ধনাত্মক এবং সর্বোচ্চ ৪ দশমিক স্থান হতে হবে"],
        "wm.pda_qty_exceed" => ["累计数量超过计划或应领/欠领数量", "Cumulative quantity exceeds planned or remaining quantity", "A quantidade acumulada excede o planejado ou restante", "La quantité cumulée dépasse le prévu ou le restant", "مجموعی مقدار منصوبہ یا باقی مقدار سے زیادہ ہے", "সঞ্চিত পরিমাণ পরিকল্পিত বা অবশিষ্ট পরিমাণ ছাড়িয়েছে"],
        "wm.pda_location_invalid" => ["库位不存在、失效、冻结或与单据不一致", "Location is missing, disabled, frozen or inconsistent with the document", "Local inexistente, desativado, congelado ou inconsistente com o documento", "Emplacement absent, désactivé, gelé ou incohérent avec le document", "لوکیشن موجود نہیں، غیر فعال، منجمد یا دستاویز سے مطابقت نہیں رکھتی", "লোকেশন নেই, নিষ্ক্রিয়, হিমায়িত বা দাখিলের সাথে অসঙ্গত"],
        "wm.pda_batch_invalid" => ["批次不存在、状态不可用或与单据不一致", "Batch is missing, unavailable or inconsistent with the document", "Lote inexistente, indisponível ou inconsistente com o documento", "Lot absent, indisponible ou incohérent avec le document", "بیچ موجود نہیں، دستیاب نہیں یا دستاویز سے مطابقت نہیں رکھتا", "ব্যাচ নেই, অনুপলব্ধ বা দাখিলের সাথে অসঙ্গত"],
        "wm.pda_stock_shortage" => ["库存可用量不足或存在多行冲突", "Insufficient available stock or multiple stock rows conflict", "Estoque disponível insuficiente ou linhas de estoque conflitantes", "Stock disponible insuffisant ou plusieurs lignes en conflit", "دستیاب اسٹاک ناکافی ہے یا متعدد اسٹاک لائنیں متصادم ہیں", "পর্যাপ্ত স্টক নেই বা একাধিক স্টক সারি সংঘর্ষে আছে"],
        "wm.pda_return_source_invalid" => ["原发料来源无效、重复或超过可退量", "Original issue source is invalid, duplicated or exceeds returnable quantity", "Origem de emissão inválida, duplicada ou excede a quantidade devolvível", "Source d'émission invalide, dupliquée ou dépasse la quantité retournable", "اصل ایشو ذریعہ غلط، تکراری یا قابل واپسی مقدار سے زیادہ ہے", "মূল ইস্যু উৎস অবৈধ, ডুপ্লিকেট বা ফেরতযোগ্য পরিমাণের বেশি"],
        "wm.pda_return_finish_invalid" => ["退料单无实退记录、明细异常或退料类型不合法", "Return has no actual quantity, invalid lines or illegal return type", "Devolução sem quantidade real, linhas inválidas ou tipo ilegal", "Retour sans quantité réelle, lignes invalides ou type illégal", "واپسی میں حقیقی مقدار نہیں، لائنیں غلط یا قسم غیر قانونی ہے", "ফেরতে প্রকৃত পরিমাণ নেই, সারি অবৈধ বা ধরন অবৈধ"],
        "wm.pda_handover_finish_invalid" => ["交接单无实交记录或明细/库位异常", "Handover has no actual quantity or invalid lines/locations", "Transferência sem quantidade real ou linhas/locais inválidos", "Remise sans quantité réelle ou lignes/emplacements invalides", "حوالگی میں حقیقی مقدار نہیں یا لائنیں/لوکیشنز غلط ہیں", "হস্তান্তরে প্রকৃত পরিমাণ নেই বা সারি/লোকেশন অবৈধ"],
        "wm.pda_transfer_takeoff_invalid" => ["移库行已下架、源库位不符、数量不符或库存不足", "Transfer line already taken off, source location or quantity mismatch, or insufficient stock", "Linha de transferência já baixada, local de origem ou quantidade divergente ou estoque insuficiente", "Ligne de transfert déjà déchargée, emplacement source ou quantité incohérent ou stock insuffisant", "ٹرانسفر لائن پہلے ہی اتار چکی ہے، ماخذ لوکیشن یا مقدار مختلف یا اسٹاک ناکافی ہے", "ট্রান্সফার সারি ইতিমধ্যে নামানো হয়েছে, উৎস লোকেশন বা পরিমাণ অসঙ্গত বা স্টক অপর্যাপ্ত"],
        "wm.pda_transfer_shelf_invalid" => ["未完成全部下架、目标库位缺失或扫码库位与目标不一致", "Not all lines taken off, target location missing or scanned locations mismatch targets", "Nem todas as linhas baixadas, local de destino ausente ou locais digitalizados divergentes", "Toutes les lignes ne sont pas déchargées, emplacement cible absent ou emplacements scannés incohérents", "تمام لائنیں نہیں اتاری گئیں، ہدف لوکیشن نہیں یا اسکین شدہ لوکیشنز مطابقت نہیں رکھتیں", "সমস্ত সারি নামানো হয়নি, লক্ষ্য লোকেশন নেই বা স্ক্যান করা লোকেশন অসঙ্গত"],
        "wm.pda_transfer_locked" => ["移库单当前状态不允许该操作", "Current transfer status does not allow this operation", "O status atual da transferência não permite esta operação", "Le statut actuel du transfert ne permet pas cette opération", "ٹرانسفر کی موجودہ حالت اس عمل کی اجازت نہیں دیتی", "বর্তমান ট্রান্সফার অবস্থা এই কাজের অনুমতি দেয় না"],
        "wm.pda_shortage_required" => ["存在未领满的行，请继续拣货或声明缺货完成", "Some lines are not fully issued; continue picking or declare shortage", "Algumas linhas não foram totalmente emitidas; continue ou declare falta", "Certaines lignes ne sont pas totalement émises ; continuez ou déclarez un manque", "کچھ لائنیں مکمل جاری نہیں ہوئیں، جاری رکھیں یا کمی کا اعلان کریں", "কিছু সারি সম্পূর্ণ ইস্যু হয়নি; চালিয়ে যান বা ঘাটতি ঘোষণা করুন"],
        "wm.pda_issue_invalid" => ["发料单或行无效、已关闭或缺货声明不匹配", "Issue document or line is invalid, closed or shortage declaration does not match", "Documento ou linha de emissão inválido, fechado ou declaração de falta incompatível", "Document ou ligne d'émission invalide, fermé ou déclaration de manque incohérente", "ایشو دستاویز یا لائن غلط، بند یا کمی کا اعلان مطابقت نہیں رکھتا", "ইস্যু দাখিল বা সারি অবৈধ, বন্ধ বা ঘাটতি ঘোষণা অসঙ্গত"],
        "wm.pda_shortage_default" => ["缺货", "Shortage", "Falta", "Manque", "کمی", "ঘাটতি"],
        "wm.pda_sales_material" => ["仅支持普通物料（非 SN、非严格追踪）的 PDA 销售出库", "PDA sales issue supports ordinary materials only (no SN or strict tracking)", "A saída PDA suporta apenas materiais comuns (sem SN ou rastreamento estrito)", "La sortie PDA ne prend en charge que les matières ordinaires (sans SN ni suivi strict)", "PDA سیلز ایشو صرف عام مٹیریل کے لیے ہے (SN یا سخت ٹریکنگ کے بغیر)", "PDA বিক্রয় ইস্যু শুধু সাধারণ উপাদানের জন্য (SN বা কঠোর ট্র্যাকিং ছাড়া)"],
        "wm.pda_sales_plan_changed" => ["原计划已改变，请重新读取并核对", "Original plan changed; reload and verify again", "O plano original mudou; recarregue e verifique novamente", "Le plan d'origine a changé ; rechargez et vérifiez", "اصل منصوبہ تبدیل ہو گیا، دوبارہ پڑھ کر تصدیق کریں", "মূল পরিকল্পনা পরিবর্তিত হয়েছে; পুনরায় লোড করে যাচাই করুন"],
        "wm.pda_sales_command_conflict" => ["原 commandId 已绑定不同完整意图", "commandId is already bound to a different full intent", "commandId já está vinculado a outra intenção completa", "commandId est déjà lié à une autre intention complète", "commandId پہلے ہی مختلف مکمل ارادے سے منسلک ہے", "commandId ইতিমধ্যে ভিন্ন সম্পূর্ণ উদ্দেশ্যে আবদ্ধ"],
        "wm.pda_sales_incomplete" => ["尚未完成全部原计划核对", "Not all original plan quantities are checked", "Nem todas as quantidades do plano original foram conferidas", "Toutes les quantités du plan d'origine ne sont pas vérifiées", "اصل منصوبے کی تمام مقداریں جانچی نہیں گئیں", "মূল পরিকল্পনার সব পরিমাণ যাচাই হয়নি"],
        "wm.pda_sales_not_confirmed" => ["只有已确认（CONFIRMED）的出库单可进行数量核对", "Only CONFIRMED sales issues can be quantity-checked", "Apenas saídas CONFIRMED podem ser conferidas", "Seules les sorties CONFIRMED peuvent être vérifiées", "صرف CONFIRMED سیلز ایشو کی مقدار جانچی جا سکتی ہے", "শুধু CONFIRMED বিক্রয় ইস্যুর পরিমাণ যাচাই করা যায়"],
        "wm.pda_sales_already_completed" => ["销售出库单已完成，禁止重复过账", "Sales issue is already completed; duplicated posting is forbidden", "A saída já foi concluída; postagem duplicada proibida", "La sortie est déjà terminée ; double écriture interdite", "سیلز ایشو مکمل ہے، دوبارہ پوسٹنگ منع ہے", "বিক্রয় ইস্যু সম্পন্ন; পুনরায় পোস্টিং নিষিদ্ধ"],
        "sys.field_invalid" => ["字段权限配置不合法（表或列不存在）", "Invalid field permission (table or column not found)", "Permissão de campo inválida (tabela ou coluna não encontrada)", "Permission de champ invalide (table ou colonne introuvable)", "فیلڈ اجازت غلط ہے (ٹیبل یا کالم موجود نہیں)", "ফিল্ড অনুমতি অবৈধ (টেবিল বা কলাম পাওয়া যায়নি)"],
        "sys.upload_too_large" => ["上传文件超过大小限制（最大 20MB）", "Uploaded file exceeds the size limit (max 20MB)", "O arquivo enviado excede o limite de tamanho (máx. 20MB)", "Le fichier téléversé dépasse la taille maximale (20 Mo)", "اپ لوڈ کردہ فائل سائز کی حد (زیادہ سے زیادہ 20MB) سے تجاوز کرتی ہے", "আপলোড করা ফাইল আকার সীমা (সর্বোচ্চ 20MB) ছাড়িয়ে গেছে"],
        "material.name_required" => ["物料名称不能为空", "Material name is required", "O nome do material é obrigatório", "Le nom du matériau est obligatoire", "مواد کا نام درکار ہے", "উপাদানের নাম আবশ্যক"],
        "material.type_invalid" => ["物料类型必须为 1-4", "Material type must be between 1 and 4", "O tipo de material deve estar entre 1 e 4", "Le type de matériau doit être compris entre 1 et 4", "مواد کی قسم 1 سے 4 کے درمیان ہونی چاہیے", "উপাদানের ধরন 1 থেকে 4 এর মধ্যে হতে হবে"],
        "material.category_required" => ["物料分类不能为空", "Material category is required", "A categoria do material é obrigatória", "La catégorie du matériau est obligatoire", "مواد کی درجہ بندی درکار ہے", "উপাদানের শ্রেণি আবশ্যক"],
        "material.code_exists" => ["物料编码已存在", "Material code already exists", "O código do material já existe", "Le code du matériau existe déjà", "مواد کا کوڈ پہلے سے موجود ہے", "উপাদানের কোড ইতিমধ্যে বিদ্যমান"],
        "material.not_found" => ["物料不存在", "Material not found", "Material não encontrado", "Matériau introuvable", "مواد موجود نہیں", "উপাদান পাওয়া যায়নি"],
        "material.create_missing" => ["物料创建后未找到", "Material not found after creation", "Material não encontrado após a criação", "Matériau introuvable après création", "تخلیق کے بعد مواد نہیں ملا", "তৈরির পরে উপাদান পাওয়া যায়নি"],
        "material.update_missing" => ["物料更新后未找到", "Material not found after update", "Material não encontrado após atualização", "Matériau introuvable après mise à jour", "اپ ڈیٹ کے بعد مواد نہیں ملا", "হালনাগাদের পরে উপাদান পাওয়া যায়নি"],
        "material.concurrent" => ["物料已被其他操作修改，请刷新后重试", "Material was modified by another operation, please refresh and retry", "O material foi modificado por outra operação, atualize e tente novamente", "Le matériau a été modifié par une autre opération, veuillez actualiser et réessayer", "مواد کسی دوسرے عمل سے تبدیل ہو چکا ہے، ریفریش کر کے دوبارہ کوشش کریں", "অন্য একটি কাজে উপাদান পরিবর্তিত হয়েছে, রিফ্রেশ করে আবার চেষ্টা করুন"],
        "material.id_invalid" => ["物料ID格式不正确", "Invalid material ID format", "Formato de ID de material inválido", "Format d'ID de matériau invalide", "مواد آئی ڈی کا فارمیٹ غلط ہے", "উপাদান আইডির বিন্যাস অবৈধ"],
        "material.id_required" => ["物料ID不能为空", "Material ID is required", "O ID do material é obrigatório", "L'ID du matériau est obligatoire", "مواد آئی ڈی درکار ہے", "উপাদান আইডি আবশ্যক"],
        "pay.refund_exceeds" => ["退款金额超过可退金额", "Refund amount exceeds the refundable amount", "O valor do reembolso excede o valor reembolsável", "Le montant du remboursement dépasse le montant remboursable", "رقم واپسی قابل واپسی رقم سے زیادہ ہے", "ফেরতের পরিমাণ ফেরতযোগ্য পরিমাণের চেয়ে বেশি"],
        "so.not_found" => ["销售订单不存在", "Sales order not found", "Pedido de venda não encontrado", "Commande de vente introuvable", "سیلز آرڈر موجود نہیں", "বিক্রয় অর্ডার পাওয়া যায়নি"],
        "so.code_exists" => ["销售订单编号已存在", "Sales order number already exists", "Número do pedido já existe", "Numéro de commande déjà existant", "سیلز آرڈر نمبر پہلے سے موجود ہے", "বিক্রয় অর্ডার নম্বর ইতিমধ্যে বিদ্যমান"],
        "so.not_editable" => ["只有草稿或已驳回销售订单可以修改", "Only draft or rejected sales orders can be modified", "Apenas pedidos em rascunho ou rejeitados podem ser alterados", "Seules les commandes brouillon ou rejetées peuvent être modifiées", "صرف ڈرافٹ یا مسترد سیلز آرڈر تبدیل ہو سکتے ہیں", "শুধু খসড়া বা প্রত্যাখ্যাত বিক্রয় অর্ডার পরিবর্তন করা যায়"],
        "so.line_linked" => ["订单行已关联下游单据，不能删除", "Order line is linked to downstream documents and cannot be deleted", "A linha do pedido está vinculada a documentos posteriores e não pode ser excluída", "La ligne de commande est liée à des documents aval et ne peut être supprimée", "آرڈر لائن منسلک دستاویزات سے جڑی ہے، حذف نہیں ہو سکتی", "অর্ডার লাইন ডাউনস্ট্রিম নথির সাথে যুক্ত, মুছে ফেলা যাবে না"],
        "so.concurrent" => ["销售订单状态已被并发操作变更，请刷新后重试", "Sales order status was changed by a concurrent operation, please refresh and retry", "O status do pedido foi alterado por outra operação, atualize e tente novamente", "Le statut de la commande a été modifié par une opération concurrente, actualisez et réessayez", "سیلز آرڈر کی حیثیت بیک وقت تبدیل ہو چکی ہے، ریفریش کر کے دوبارہ کوشش کریں", "বিক্রয় অর্ডারের অবস্থা সমান্তরাল কাজে পরিবর্তিত হয়েছে, রিফ্রেশ করে আবার চেষ্টা করুন"],
        "so.confirm_not_allowed" => ["当前状态不允许确认销售订单", "Current status does not allow confirming the sales order", "O status atual não permite confirmar o pedido", "Le statut actuel ne permet pas de confirmer la commande", "موجودہ حیثیت سیلز آرڈر کی تصدیق کی اجازت نہیں دیتی", "বর্তমান অবস্থা বিক্রয় অর্ডার নিশ্চিত করার অনুমতি দেয় না"],
        "so.approval_pending" => ["订单已选择审批流程，请完成审批后确认", "The order has an approval flow, please complete approval first", "O pedido possui fluxo de aprovação, conclua a aprovação antes", "La commande a un fluxo d'approbation, terminez-le avant de confirmer", "آرڈر میں منظوری کا عمل ہے، منظوری مکمل کر کے تصدیق کریں", "অর্ডারে অনুমোদন প্রবাহ আছে, অনুমোদন শেষ করে নিশ্চিত করুন"],
        "so.credit_missing" => ["订单未关联来源客户，无法执行信用检查", "Order has no customer, cannot run credit check", "Pedido sem cliente, não é possível verificar crédito", "Commande sans client, impossible de vérifier le crédit", "آرڈر میں گاہک نہیں، کریڈٹ جانچ نہیں ہو سکتی", "অর্ডারে গ্রাহক নেই, ক্রেডিট যাচাই সম্ভব নয়"],
        "so.credit_limit_exceeded" => ["客户信用额度不足，无法确认销售订单", "Client credit limit exceeded, cannot confirm the sales order", "Limite de crédito do cliente excedido, não é possível confirmar o pedido", "Limite de crédit du client dépassée, impossible de confirmer la commande", "گاہک کی کریڈٹ حد سے تجاوز، سیلز آرڈر کی تصدیق نہیں ہو سکتی", "গ্রাহকের ক্রেডিট সীমা অতিক্রান্ত, বিক্রয় অর্ডার নিশ্চিত করা যাবে না"],
        "so.fx_missing" => ["订单日期缺少可用的人民币汇率", "No available CNY exchange rate for the order date", "Sem taxa de câmbio CNY disponível para a data", "Aucun taux CNY disponible pour la date", "آرڈر تاریخ کے لیے CNY زر مبادلہ کی شرح دستیاب نہیں", "অর্ডারের তারিখে CNY বিনিময় হার উপলব্ধ নেই"],
        "so.action_not_allowed" => ["订单状态不允许办理该动作", "Order status does not allow this action", "O status do pedido não permite esta ação", "Le statut de la commande n'autorise pas cette action", "آرڈر کی حیثیت یہ عمل کی اجازت نہیں دیتی", "অর্ডারের অবস্থা এই কাজের অনুমতি দেয় না"],
        "wf.form_required" => ["表单必填字段未填写", "Required form fields are missing", "Campos obrigatórios do formulário não preenchidos", "Des champs obligatoires du formulaire sont manquants", "فارم کے لازمی فیلڈز خالی ہیں", "ফর্মের আবশ্যক ঘরগুলি পূরণ করা হয়নি"],
        "security.replay" => ["请求已过期或重复提交（防重放校验失败）", "Request expired or replayed (anti-replay check failed)", "Requisição expirada ou repetida (verificação anti-replay falhou)", "Requête expirée ou rejouée (contrôle anti-rejeu échoué)", "درخواست کی میعاد ختم یا دہرائی گئی (اینٹی ری پلے ناکام)", "অনুরোধের সময় শেষ বা পুনরাবৃত্তি (অ্যান্টি-রিপ্লে ব্যর্থ)"],
        "security.rate_limited" => ["请求过于频繁，请稍后重试", "Too many requests, please retry later", "Muitas requisições, tente novamente mais tarde", "Trop de requêtes, veuillez réessayer plus tard", "بہت زیادہ درخواستیں، بعد میں کوشش کریں", "অনেক বেশি অনুরোধ, পরে আবার চেষ্টা করুন"],
        "amount.percent_range" => ["税率和折扣率必须在零到一百之间", "Tax and discount rates must be between 0 and 100", "Taxa de imposto e desconto devem estar entre 0 e 100", "Les taux de taxe et de remise doivent être entre 0 et 100", "ٹیکس اور رعایت کی شرح صفر سے سو کے درمیان ہونی چاہیے", "কর ও ছাড়ের হার শূন্য থেকে একশোর মধ্যে হতে হবে"],
        "amount.negative" => ["成交数量和单价不能为负数", "Quantity and unit price cannot be negative", "Quantidade e preço unitário não podem ser negativos", "La quantité et le prix unitaire ne peuvent être négatifs", "مقدار اور فی یونٹ قیمت منفی نہیں ہو سکتے", "পরিমাণ ও একক মূল্য ঋণাত্মক হতে পারে না"],
        "amount.partition" => ["成交金额分摊数量超出原业务范围", "Allocated amount quantity exceeds the original business range", "A quantidade distribuída excede o intervalo original", "La quantité répartie dépasse la plage d'origine", "تقسیم شدہ مقدار اصل دائرے سے تجاوز کرتی ہے", "বণ্টিত পরিমাণ মূল পরিসর ছাড়িয়ে গেছে"],
        "amount.overflow" => ["金额计算溢出", "Amount calculation overflow", "Estouro no cálculo do valor", "Débordement du calcul du montant", "رقم کے حساب میں اوور فلو", "পরিমাণ গণনায় ওভারফ্লো"],
        "integration.msg_required" => ["消息内容不能为空", "Message is required", "Mensagem obrigatória", "Le message est obligatoire", "پیغام درکار ہے", "বার্তা আবশ্যক"],
        "integration.llm_not_configured" => ["LLM 未配置：请设置 LLM_BASE_URL、LLM_API_KEY、LLM_MODEL", "LLM not configured: set LLM_BASE_URL, LLM_API_KEY and LLM_MODEL", "LLM não configurado: defina LLM_BASE_URL, LLM_API_KEY e LLM_MODEL", "LLM non configuré : définissez LLM_BASE_URL, LLM_API_KEY et LLM_MODEL", "LLM ترتیب نہیں: LLM_BASE_URL، LLM_API_KEY اور LLM_MODEL سیٹ کریں", "LLM কনফিগার হয়নি: LLM_BASE_URL, LLM_API_KEY ও LLM_MODEL সেট করুন"],
        "integration.llm_call_failed" => ["LLM 调用失败", "LLM call failed", "Falha ao chamar LLM", "Échec de l'appel LLM", "LLM کال ناکام", "LLM কল ব্যর্থ"],
        "integration.llm_http_error" => ["LLM 返回错误", "LLM returned an error", "LLM retornou erro", "LLM a renvoyé une erreur", "LLM نے غلطی واپس کی", "LLM ত্রুটি ফিরিয়েছে"],
        "integration.llm_parse_failed" => ["LLM 响应解析失败", "Failed to parse LLM response", "Falha ao analisar resposta LLM", "Échec d'analyse de la réponse LLM", "LLM جواب کی تجزیہ ناکام", "LLM প্রতিক্রিয়া বিশ্লেষণ ব্যর্থ"],
        "integration.default_prompt" => ["你是 hede_ERP 助手。优先依据以下企业知识库回答；资料不足时直接说明。", "You are the hede_ERP assistant. Answer based on the enterprise knowledge below; say so if information is insufficient.", "Você é o assistente hede_ERP. Responda com base no conhecimento abaixo; diga se faltar informação.", "Vous êtes l'assistant hede_ERP. Répondez selon les connaissances ci-dessous ; signalez si les informations manquent.", "آپ hede_ERP اسسٹنٹ ہیں۔ نیچے دیے ادارہ جاتی علم کی بنیاد پر جواب دیں؛ معلومات کم ہوں تو بتا دیں۔", "আপনি hede_ERP সহায়ক। নিচের এন্টারপ্রাইজ জ্ঞান অনুযায়ী উত্তর দিন; তথ্য কম হলে জানান।"],
        "integration.no_knowledge" => ["（暂无知识库内容）", "(No knowledge base content)", "(Sem conteúdo na base de conhecimento)", "(Aucun contenu de base de connaissances)", "(علمی بنیاد خالی ہے)", "(জ্ঞানভাণ্ডারে বিষয়বস্তু নেই)"],
        "integration.webhook_name_required" => ["Webhook 名称不能为空", "Webhook name is required", "Nome do Webhook é obrigatório", "Le nom du Webhook est obligatoire", "Webhook کا نام درکار ہے", "Webhook নাম আবশ্যক"],
        "integration.webhook_url_scheme" => ["Webhook 地址必须以 http:// 或 https:// 开头", "Webhook URL must start with http:// or https://", "URL do Webhook deve começar com http:// ou https://", "L'URL du Webhook doit commencer par http:// ou https://", "Webhook URL کو http:// یا https:// سے شروع ہونا چاہیے", "Webhook URL অবশ্যই http:// বা https:// দিয়ে শুরু হতে হবে"],
        "integration.device_code_required" => ["deviceCode 不能为空", "deviceCode is required", "deviceCode é obrigatório", "deviceCode est obligatoire", "deviceCode درکار ہے", "deviceCode আবশ্যক"],
        "integration.knowledge_required" => ["知识库文档标题和内容不能为空", "Knowledge document title and content are required", "Título e conteúdo do documento são obrigatórios", "Le titre et le contenu du document sont obligatoires", "دستاویز کا عنوان اور مواد درکار ہے", "নথির শিরোনাম ও বিষয়বস্তু আবশ্যক"],
        "integration.tool_name_required" => ["工具名称不能为空", "Tool name is required", "Nome da ferramenta é obrigatório", "Le nom de l'outil est obligatoire", "ٹول کا نام درکار ہے", "টুলের নাম আবশ্যক"],
        "integration.tool_exists" => ["工具名称已存在", "Tool name already exists", "Nome da ferramenta já existe", "Le nom de l'outil existe déjà", "ٹول کا نام پہلے سے موجود ہے", "টুলের নাম ইতিমধ্যে বিদ্যমান"],
        "integration.tool_endpoint_missing" => ["该工具未配置 endpoint", "This tool has no endpoint configured", "Esta ferramenta não possui endpoint", "Cet outil n'a pas d'endpoint configuré", "اس ٹول کا endpoint ترتیب نہیں", "এই টুলে endpoint কনফিগার নেই"],
        "integration.tool_not_found" => ["工具不存在", "Tool not found", "Ferramenta não encontrada", "Outil introuvable", "ٹول موجود نہیں", "টুল পাওয়া যায়নি"],
        "pay.channel.MOCK" => ["模拟支付", "Mock Payment", "Pagamento Simulado", "Paiement simulé", "نقلی ادائیگی", "সিমুলেটেড পেমেন্ট"],
        "pay.channel.ALIPAY" => ["支付宝", "Alipay", "Alipay", "Alipay", "Alipay", "Alipay"],
        "pay.channel.WECHAT" => ["微信支付", "WeChat Pay", "WeChat Pay", "WeChat Pay", "WeChat Pay", "WeChat Pay"],
        "pay.channel.UNIONPAY" => ["银联", "UnionPay", "UnionPay", "UnionPay", "UnionPay", "UnionPay"],
        "pay.channel.BANK" => ["银行转账", "Bank Transfer", "Transferência Bancária", "Virement bancaire", "بینک ٹرانسفر", "ব্যাংক স্থানান্তর"],
        "pay.callback.bad_signature" => ["支付回调签名校验失败", "Payment callback signature verification failed", "Falha na verificação da assinatura do callback", "Échec de vérification de la signature du callback", "پیمنٹ کال بیک دستخط کی تصدیق ناکام", "পেমেন্ট কলব্যাক স্বাক্ষর যাচাই ব্যর্থ"],
        "pay.callback.not_configured" => ["支付回调密钥未配置", "Payment callback secret not configured", "Segredo de callback não configurado", "Secret de callback non configuré", "کال بیک سیکرٹ ترتیب نہیں", "কলব্যাক সিক্রেট কনফিগার নেই"],
        "security.check.captchaDebug" => ["关闭验证码调试模式", "Disable captcha debug mode", "Desativar modo de depuração do captcha", "Désactiver le mode debug du captcha", "کیپچا ڈیبگ بند کریں", "ক্যাপচা ডিবাগ বন্ধ করুন"],
        "security.check.jwtSecret" => ["替换默认 JWT 密钥（至少 24 字符）", "Replace default JWT secret (at least 24 chars)", "Substituir segredo JWT padrão (mín. 24 caracteres)", "Remplacer le secret JWT par défaut (min. 24 caractères)", "ڈیفالٹ JWT سیکرٹ بدلیں (کم از کم 24 حروف)", "ডিফল্ট JWT সিক্রেট প্রতিস্থাপন করুন (অন্তত 24 অক্ষর)"],
        "security.check.corsOrigins" => ["配置 CORS 白名单", "Configure CORS origin whitelist", "Configurar lista de origens CORS", "Configurer la liste blanche CORS", "CORS اجازت فہرست ترتیب دیں", "CORS ওয়ার্ল্ডলিস্ট কনফিগার করুন"],
        "security.check.webhookPrivate" => ["关闭 Webhook 私网放行", "Disable Webhook private network access", "Desativar acesso de rede privada do Webhook", "Désactiver l'accès réseau privé du Webhook", "Webhook نجی نیٹ ورک رسائی بند کریں", "Webhook প্রাইভেট নেটওয়ার্ক অ্যাক্সেস বন্ধ করুন"],
        "security.check.redis" => ["启用 Redis 缓存会话", "Enable Redis cache and sessions", "Ativar cache e sessões Redis", "Activer cache et sessions Redis", "Redis کیش اور سیشن فعال کریں", "Redis ক্যাশ ও সেশন সক্রিয় করুন"],
        "security.check.demoAccounts" => ["生产环境禁用演示账号", "Disable demo accounts in production", "Desativar contas demo em produção", "Désactiver les comptes démo en production", "پروڈکشن میں ڈیمو اکاؤنٹس بند کریں", "প্রোডাকশনে ডেমো অ্যাকাউন্ট নিষ্ক্রিয় করুন"],
        "security.note.env" => ["生产部署请设置 HEDE_ERP_ENV=production 并关闭 HEDE_ERP_CAPTCHA_DEBUG", "Set HEDE_ERP_ENV=production and disable HEDE_ERP_CAPTCHA_DEBUG in production", "Defina HEDE_ERP_ENV=production e desative HEDE_ERP_CAPTCHA_DEBUG", "Définissez HEDE_ERP_ENV=production et désactivez HEDE_ERP_CAPTCHA_DEBUG", "پروڈکشن میں HEDE_ERP_ENV=production سیٹ کریں اور HEDE_ERP_CAPTCHA_DEBUG بند کریں", "প্রোডাকশনে HEDE_ERP_ENV=production সেট করুন ও HEDE_ERP_CAPTCHA_DEBUG বন্ধ করুন"],
        "security.note.secret" => ["设置自定义 JWT 强密钥与 CORS 白名单", "Set a custom strong JWT secret and CORS whitelist", "Defina segredo JWT forte e lista de origens CORS", "Définissez un secret JWT fort et une liste blanche CORS", "مضبوط JWT سیکرٹ اور CORS فہرست ترتیب دیں", "শক্তিশালী JWT সিক্রেট ও CORS ওয়ার্ল্ডলিস্ট সেট করুন"],
        "security.note.network" => ["仅可信内网开启 Webhook 私网放行，生产启用 Redis 与禁用演示账号", "Enable Webhook private access only on trusted intranets; use Redis and disable demo accounts in production", "Habilite rede privada do Webhook só em intranet confiável; use Redis e desative contas demo em produção", "Activez le réseau privé Webhook uniquement sur intranet fiable ; utilisez Redis et désactivez les comptes démo en production", "Webhook نجی رسائی صرف قابل اعتماد انٹرانیٹ پر؛ پروڈکشن میں Redis اور ڈیمو اکاؤنٹس بند کریں", "Webhook প্রাইভেট অ্যাক্সেস শুধু বিশ্বস্ত ইন্ট্রানেটে; প্রোডাকশনে Redis ও ডেমো অ্যাকাউন্ট বন্ধ করুন"],
        _ => return None,
    };
    let _ = pick;
    Some(texts)
}
