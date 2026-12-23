(function () {
  "use strict";

  // Day 50 / Batch H-2：erp/sch 排班考勤前端（9 页 + 六语言 + 菜单权限按钮）。
  // 复用 workspace.js 的 api / openModal / confirm / toast / can。
  var root = window.hede_ERP;
  if (!root || !root.registerPage) return;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var LOC = ["zh", "en", "pt", "fr", "ur", "bn"];
  var SCH_TEXTS = {
    schDir: ["排班考勤", "Scheduling & Attendance", "Escalas e Frequência", "Planification et Présence", "شیڈولنگ اور حاضری", "সময়সূচি ও উপস্থিতি"],
    schPlanTitle: ["排班计划", "Schedule Plans", "Planos de Escala", "Plans de planification", "شیڈول پلان", "সময়সূচি পরিকল্পনা"],
    schPlanDesc: ["排班计划列表：新增/编辑/删除、预览、发布与关闭。", "Schedule plans: create, edit, delete, preview, publish and close.", "Planos de escala: criar, editar, excluir, visualizar, publicar e fechar.", "Plans de planification : créer, modifier, supprimer, prévisualiser, publier et clôturer.", "شیڈول پلان: بنائیں، ترمیم، حذف، پیش نظارہ، شائع اور بند کریں۔", "সময়সূচি পরিকল্পনা: তৈরি, সম্পাদনা, মুছে ফেলা, প্রিভিউ, প্রকাশ ও বন্ধ।"],
    schEmpTitle: ["员工排班", "Employee Schedules", "Escalas de Funcionários", "Plannings des employés", "ملازمین کی شفٹیں", "কর্মচারী সময়সূচি"],
    schEmpDesc: ["员工排班明细：按计划/员工/班组/班次维护班次日期，支持生成排班。", "Employee schedule rows by plan, worker, team and shift, with generation.", "Escalas por plano, funcionário, equipe e turno, com geração.", "Lignes de planning par plan, employé, équipe et poste, avec génération.", "ملازم شیڈول: پلان، کارکن، ٹیم اور شفٹ کے مطابق، تخلیق کے ساتھ۔", "কর্মচারী সময়সূচি: পরিকল্পনা, কর্মী, দল ও শিফট অনুযায়ী, জেনারেটসহ।"],
    schAttTitle: ["考勤记录", "Attendance Records", "Registros de Frequência", "Registres de présence", "حاضری ریکارڈ", "উপস্থিতি রেকর্ড"],
    schAttDesc: ["考勤记录：打卡时间、迟到早退、加班、状态与人脸核验标记。", "Attendance: clock times, late/early minutes, overtime, status and face verification marks.", "Frequência: horários, atrasos, horas extras, status e verificação facial.", "Présence : pointages, retards, heures supplémentaires, statut et vérification faciale.", "حاضری: پنچ وقت، تاخیر/جلدی، اوور ٹائم، حالت اور چہرہ تصدیق۔", "উপস্থিতি: পাঞ্চ সময়, দেরি/আগে, ওভারটাইম, অবস্থা ও মুখ যাচাই।"],
    schShiftTitle: ["班次设置", "Shift Settings", "Configurações de Turno", "Paramètres des postes", "شفٹ سیٹنگز", "শিফট সেটিংস"],
    schShiftDesc: ["班次定义：起止时间、工时、跨日、休息时段与迟到早退阈值。", "Shift definitions: times, work hours, cross-day, breaks and thresholds.", "Definições de turno: horários, horas, virada de dia, intervalos e limites.", "Définition des postes : horaires, heures, nuit, pauses et seuils.", "شفٹ تعریف: اوقات، کام کے گھنٹے، کراس ڈے، وقفے اور حدود۔", "শিফট সংজ্ঞা: সময়, কর্মঘণ্টা, ক্রস-ডে, বিরতি ও সীমা।"],
    schTeamTitle: ["班组管理", "Team Management", "Gerenciamento de Equipes", "Gestion des équipes", "ٹیم مینجمنٹ", "দল ব্যবস্থাপনা"],
    schTeamDesc: ["班组档案：编码、名称、车间、负责人、人数与冲突检查。", "Teams: code, name, workshop, leader, headcount and overlap check.", "Equipes: código, nome, oficina, líder, efetivo e verificação de conflitos.", "Équipes : code, nom, atelier, responsable, effectif et contrôle des chevauchements.", "ٹیمیں: کوڈ، نام، ورکشاپ، لیڈر، تعداد اور اوورلیپ جانچ۔", "দল: কোড, নাম, ওয়ার্কশপ, নেতা, জনসংখ্যা ও ওভারল্যাপ যাচাই।"],
    schHolidayTitle: ["节假日管理", "Holiday Management", "Gerenciamento de Feriados", "Gestion des jours fériés", "تعطیلات کا انتظام", "ছুটির ব্যবস্থাপনা"],
    schHolidayDesc: ["节假日与调休日期维护，支持按日期区间批量生成。", "Holidays and working-day overrides, with batch generation by date range.", "Feriados e dias úteis especiais, com geração em lote por intervalo.", "Jours fériés et jours travaillés, avec génération par plage de dates.", "تعطیلات اور ورکنگ ڈے، تاریخ رینج سے بیچ تخلیق کے ساتھ۔", "ছুটি ও কর্মদিবস, তারিখ পরিসর থেকে ব্যাচ তৈরিসহ।"],
    schPunchTitle: ["打卡规则", "Punch Rules", "Regras de Ponto", "Règles de pointage", "پنچ رولز", "পাঞ্চ নিয়ম"],
    schPunchDesc: ["打卡规则：班次、允许打卡时段、定位半径、外勤/补卡开关与预览。", "Punch rules: shift, allowed windows, radius, outdoor/supplement switches and preview.", "Regras de ponto: turno, janelas, raio, exterior/ajuste e visualização.", "Règles de pointage : poste, plages, rayon, extérieur/régularisation et aperçu.", "پنچ رولز: شفٹ، اجازت شدہ وقت، رداس، آؤٹ ڈور/درستگی اور پیش نظارہ۔", "পাঞ্চ নিয়ম: শিফট, অনুমোদিত সময়, ব্যাসার্ধ, আউটডোর/সম্পূরক ও প্রিভিউ।"],
    schApplyTitle: ["请假与补卡", "Leave & Make-up", "Licenças e Ajustes", "Congés et régularisation", "چھٹی اور پنچ درستگی", "ছুটি ও মেক-আপ"],
    schApplyDesc: ["请假申请、外勤打卡申请与补卡申请，支持审批与重试。", "Leave, outdoor punch and make-up applications with approval and retry.", "Licenças, ponto externo e regularização com aprovação e nova tentativa.", "Congés, pointage extérieur et régularisation avec validation et nouvelle tentative.", "چھٹی، آؤٹ ڈور پنچ اور درستگی درخواستں، منظوری اور دوبارہ کوشش کے ساتھ۔", "ছুটি, আউটডোর পাঞ্চ ও মেক-আপ আবেদন, অনুমোদন ও পুনঃচেষ্টাসহ।"],
    schApplyLeave: ["请假申请", "Leave Applications", "Licenças", "Demandes de congé", "چھٹی درخواستیں", "ছুটির আবেদন"],
    schApplyOutdoor: ["外勤打卡", "Outdoor Punch", "Ponto Externo", "Pointage extérieur", "آؤٹ ڈور پنچ", "আউটডোর পাঞ্চ"],
    schApplySupplement: ["补卡申请", "Make-up Applications", "Ajustes de Ponto", "Régularisations", "پنچ درستگی", "মেক-আপ আবেদন"],
    schWorkerTitle: ["员工档案", "Worker Profiles", "Perfis de Trabalhadores", "Profils des employés", "کارکن پروفائل", "কর্মী প্রোফাইল"],
    schWorkerDesc: ["员工档案：账号、工号、车间、工种、技能等级、在职状态与资质证书。", "Worker profiles: account, code, workshop, category, skill, status and certificates.", "Perfis: conta, código, oficina, categoria, habilidade, status e certificados.", "Profils : compte, code, atelier, catégorie, compétence, statut et certificats.", "کارکن پروفائل: اکاؤنٹ، کوڈ، ورکشاپ، زمرہ، ہنر، حیثیت اور سرٹیفکیٹ۔", "কর্মী প্রোফাইল: অ্যাকাউন্ট, কোড, ওয়ার্কশপ, বিভাগ, দক্ষতা, অবস্থা ও সনদ।"],
    schNew: ["新增", "New", "Novo", "Nouveau", "نیا", "নতুন"],
    schEdit: ["编辑", "Edit", "Editar", "Modifier", "ترمیم", "সম্পাদনা"],
    schSave: ["保存", "Save", "Salvar", "Enregistrer", "محفوظ کریں", "সংরক্ষণ"],
    schActions: ["操作", "Actions", "Ações", "Actions", "اعمال", "কার্য"],
    schPublish: ["发布", "Publish", "Publicar", "Publier", "شائع کریں", "প্রকাশ"],
    schClose: ["关闭", "Close", "Fechar", "Clôturer", "بند کریں", "বন্ধ"],
    schPreview: ["预览", "Preview", "Visualizar", "Aperçu", "پیش نظارہ", "প্রিভিউ"],
    schMatrix: ["排班矩阵", "Roster Matrix", "Matriz de Escala", "Matrice du planning", "شیڈول میٹرکس", "রোস্টার ম্যাট্রিক্স"],
    schGenerate: ["生成排班", "Generate", "Gerar", "Générer", "تخلیق کریں", "জেনারেট"],
    schOverlap: ["冲突检查", "Overlap", "Conflitos", "Chevauchements", "تصادم", "ওভারল্যাপ"],
    schBatch: ["批量新增", "Batch Add", "Lote", "Ajout en lot", "بیچ اضافہ", "ব্যাচ যোগ"],
    schFacePass: ["人脸通过", "Face Pass", "Face OK", "Visage OK", "چہرہ منظور", "মুখ পাস"],
    schFaceProxy: ["代打卡", "Proxy", "Proxy", "Proxy", "پروکسی", "প্রক্সি"],
    schApprove: ["通过", "Approve", "Aprovar", "Approuver", "منظور کریں", "অনুমোদন"],
    schReject: ["驳回", "Reject", "Rejeitar", "Rejeter", "مسترد کریں", "প্রত্যাখ্যান"],
    schCerts: ["资质证书", "Certificates", "Certificados", "Certificats", "سرٹیفکیٹ", "সনদ"],
    schApplyType: ["申请类型", "Application", "Aplicação", "Demande", "درخواست", "আবেদন"],
    // 字段
    schPlanCode: ["计划编码", "Plan Code", "Código do Plano", "Code du plan", "پلان کوڈ", "পরিকল্পনা কোড"],
    schPlanName: ["计划名称", "Plan Name", "Nome do Plano", "Nom du plan", "پلان نام", "পরিকল্পনা নাম"],
    schStartDate: ["开始日期", "Start Date", "Data Inicial", "Date de début", "آغاز تاریخ", "শুরুর তারিখ"],
    schEndDate: ["结束日期", "End Date", "Data Final", "Date de fin", "اختتام تاریخ", "শেষ তারিখ"],
    schPeriodType: ["周期类型", "Period Type", "Tipo de Período", "Type de période", "مدت قسم", "পর্ব ধরন"],
    schRotationType: ["轮转类型", "Rotation Type", "Tipo de Rodízio", "Type de roulement", "روٹیشن قسم", "রোটেশন ধরন"],
    schStatus: ["状态", "Status", "Status", "Statut", "حالت", "অবস্থা"],
    schRemark: ["备注", "Remark", "Observação", "Remarque", "نوٹ", "মন্তব্য"],
    schUserId: ["用户ID", "User ID", "ID do Usuário", "ID utilisateur", "یوزر آئی ڈی", "ব্যবহারকারী আইডি"],
    schDeptId: ["部门ID", "Dept ID", "ID do Departamento", "ID du service", "ڈیپارٹمنٹ آئی ڈی", "বিভাগ আইডি"],
    schWorkshopId: ["车间ID", "Workshop ID", "ID da Oficina", "ID de l'atelier", "ورکشاپ آئی ڈی", "ওয়ার্কশপ আইডি"],
    schWorkshopName: ["车间", "Workshop", "Oficina", "Atelier", "ورکشاپ", "ওয়ার্কশপ"],
    schUserName: ["姓名", "Name", "Nome", "Nom", "نام", "নাম"],
    schWorkerCode: ["工号", "Worker Code", "Código", "Code employé", "کارکن کوڈ", "কর্মী কোড"],
    schEmployeeId: ["工号(旧)", "Employee ID", "Matrícula", "Matricule", "ملازم آئی ڈی", "কর্মী আইডি"],
    schPhone: ["手机号", "Phone", "Telefone", "Téléphone", "فون", "ফোন"],
    schSex: ["性别", "Gender", "Sexo", "Sexe", "جنس", "লিঙ্গ"],
    schWorkCategory: ["工种", "Category", "Categoria", "Catégorie", "زمرہ", "বিভাগ"],
    schSkillLevel: ["技能等级", "Skill Level", "Nível de Habilidade", "Niveau de compétence", "ہنر درجہ", "দক্ষতা স্তর"],
    schWorkStatus: ["在职状态", "Work Status", "Status", "Statut", "حالت", "অবস্থা"],
    schEntryDate: ["入职日期", "Entry Date", "Admissão", "Date d'entrée", "شمولیت تاریخ", "যোগদানের তারিখ"],
    schLaborRate: ["时薪", "Labor Rate", "Valor/Hora", "Taux horaire", "اجرتی شرح", "শ্রম হার"],
    schPlanRef: ["计划ID", "Plan ID", "ID do Plano", "ID du plan", "پلان آئی ڈی", "পরিকল্পনা আইডি"],
    schWorkerId: ["员工ID", "Worker ID", "ID do Trabalhador", "ID employé", "کارکن آئی ڈی", "কর্মী আইডি"],
    schWorkerName: ["员工", "Worker", "Trabalhador", "Employé", "کارکن", "কর্মী"],
    schTeamId: ["班组ID", "Team ID", "ID da Equipe", "ID équipe", "ٹیم آئی ڈی", "দল আইডি"],
    schTeamName: ["班组", "Team", "Equipe", "Équipe", "ٹیم", "দল"],
    schShiftId: ["班次ID", "Shift ID", "ID do Turno", "ID poste", "شفٹ آئی ڈی", "শিফট আইডি"],
    schShiftName: ["班次", "Shift", "Turno", "Poste", "شفٹ", "শিফট"],
    schScheduledDate: ["排班日期", "Scheduled Date", "Data Agendada", "Date planifiée", "شیڈول تاریخ", "সময়সূচি তারিখ"],
    schStartTime: ["开始时间", "Start Time", "Hora Inicial", "Heure de début", "آغاز وقت", "শুরুর সময়"],
    schEndTime: ["结束时间", "End Time", "Hora Final", "Heure de fin", "اختتام وقت", "শেষ সময়"],
    schScheduleStatus: ["排班状态", "Schedule Status", "Status da Escala", "Statut du planning", "شیڈول حالت", "সময়সূচি অবস্থা"],
    schIsWorkingDay: ["工作日", "Working Day", "Dia Útil", "Jour travaillé", "ورکنگ ڈے", "কর্মদিবস"],
    schShiftCode: ["班次编码", "Shift Code", "Código do Turno", "Code du poste", "شفٹ کوڈ", "শিফট কোড"],
    schWorkHours: ["工时", "Work Hours", "Horas de Trabalho", "Heures travaillées", "کام کے گھنٹے", "কর্মঘণ্টা"],
    schIsCrossDay: ["跨日", "Cross Day", "Vira o Dia", "Nuit", "کراس ڈے", "ক্রস ডে"],
    schRestStart: ["休息开始", "Rest Start", "Início do Descanso", "Début pause", "آرام آغاز", "বিশ্রাম শুরু"],
    schRestEnd: ["休息结束", "Rest End", "Fim do Descanso", "Fin pause", "آرام اختتام", "বিশ্রাম শেষ"],
    schShiftCategory: ["班次类别", "Shift Category", "Categoria do Turno", "Catégorie de poste", "شفٹ قسم", "শিফট বিভাগ"],
    schColor: ["颜色", "Color", "Cor", "Couleur", "رنگ", "রং"],
    schTeamCode: ["班组编码", "Team Code", "Código da Equipe", "Code équipe", "ٹیم کوڈ", "দল কোড"],
    schTeamCategory: ["班组类别", "Team Category", "Categoria", "Catégorie", "ٹیم قسم", "দল বিভাগ"],
    schLeaderName: ["负责人", "Leader", "Líder", "Responsable", "لیڈر", "নেতা"],
    schMemberCount: ["人数", "Members", "Membros", "Effectif", "ارکان", "সদস্য"],
    schRecordDate: ["考勤日期", "Record Date", "Data", "Date", "تاریخ", "তারিখ"],
    schClockIn: ["上班打卡", "Clock In", "Entrada", "Entrée", "داخلہ پنچ", "প্রবেশ পাঞ্চ"],
    schClockOut: ["下班打卡", "Clock Out", "Saída", "Sortie", "خروج پنچ", "প্রস্থান পাঞ্চ"],
    schLateMinutes: ["迟到分钟", "Late Min", "Atraso (min)", "Retard (min)", "تاخیر منٹ", "দেরি মিনিট"],
    schLeaveEarly: ["早退分钟", "Early Min", "Saída Antecipada", "Départ anticipé", "جلدی منٹ", "আগে মিনিট"],
    schOvertime: ["加班小时", "Overtime Hrs", "Hora Extra", "Heures sup.", "اوور ٹائم", "ওভারটাইম ঘণ্টা"],
    schAttStatus: ["考勤状态", "Attendance Status", "Status de Frequência", "Statut de présence", "حاضری حالت", "উপস্থিতি অবস্থা"],
    schSourceType: ["来源", "Source", "Origem", "Source", "ذریعہ", "উৎস"],
    schHolidayDate: ["日期", "Date", "Data", "Date", "تاریخ", "তারিখ"],
    schHolidayName: ["节假日名称", "Holiday Name", "Nome do Feriado", "Nom du jour férié", "تعطیل نام", "ছুটির নাম"],
    schHolidayType: ["节假日类型", "Holiday Type", "Tipo", "Type", "قسم", "ধরন"],
    schYear: ["年份", "Year", "Ano", "Année", "سال", "বছর"],
    schRuleName: ["规则名称", "Rule Name", "Nome da Regra", "Nom de la règle", "قاعدہ نام", "নিয়ম নাম"],
    schWorkStart: ["上班时间", "Work Start", "Início", "Début", "کام شروع", "কাজ শুরু"],
    schWorkEnd: ["下班时间", "Work End", "Fim", "Fin", "کام ختم", "কাজ শেষ"],
    schLocationRadius: ["定位半径(米)", "Radius (m)", "Raio (m)", "Rayon (m)", "رداس (میٹر)", "ব্যাসার্ধ (মি)"],
    schLocationAddress: ["定位地址", "Location", "Endereço", "Adresse", "پتہ", "ঠিকানা"],
    schEnabled: ["启用", "Enabled", "Ativo", "Actif", "فعال", "সক্রিয়"],
    schLeaveType: ["请假类型", "Leave Type", "Tipo de Licença", "Type de congé", "چھٹی قسم", "ছুটির ধরন"],
    schDurationDays: ["天数", "Days", "Dias", "Jours", "دن", "দিন"],
    schReason: ["原因", "Reason", "Motivo", "Motif", "وجہ", "কারণ"],
    schPunchTime: ["打卡时间", "Punch Time", "Hora do Ponto", "Heure de pointage", "پنچ وقت", "পাঞ্চ সময়"],
    schAddress: ["地址", "Address", "Endereço", "Adresse", "پتہ", "ঠিকানা"],
    schCustomerName: ["客户", "Customer", "Cliente", "Client", "گاہک", "গ্রাহক"],
    schApplyDate: ["申请日期", "Apply Date", "Data do Pedido", "Date de demande", "درخواست تاریخ", "আবেদনের তারিখ"],
    schCertName: ["证书名称", "Certificate", "Certificado", "Certificat", "سرٹیفکیٹ نام", "সনদ নাম"],
    schCertCode: ["证书编号", "Certificate No", "Número", "Numéro", "سرٹیفکیٹ نمبر", "সনদ নম্বর"],
    schScheduleCount: ["排班数", "Schedules", "Escalas", "Plannings", "شیڈولز", "সময়সূচি"],
    schFaceStatus: ["人脸状态", "Face Status", "Face", "Visage", "چہرہ حالت", "মুখ অবস্থা"],
    schNoData: ["暂无数据", "No data", "Sem dados", "Aucune donnée", "کوئی ڈیٹا نہیں", "কোনো তথ্য নেই"]
  };
  var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
  Object.keys(SCH_TEXTS).forEach(function (key) { LOC.forEach(function (code, idx) { dict[code][key] = SCH_TEXTS[key][idx]; }); });
  if (i18n.extend) i18n.extend(dict);

  function val(v) { return v === null || v === undefined ? "" : String(v); }
  function fmtCell(v) {
    if (v === null || v === undefined || v === "") return '<span class="cell-null">—</span>';
    var s = String(v);
    if (/^\d{4}-\d{2}-\d{2}T/.test(s)) { try { return esc(i18n.formatDateTime(s)); } catch (e) { return esc(s); } }
    return esc(s);
  }
  function fieldHtml(f, row) {
    var id = "sch-f-" + f.col;
    var value = val(row ? row[f.col] : (f.def || ""));
    var input;
    if (f.type === "textarea") input = '<textarea class="textarea" id="' + id + '">' + esc(value) + "</textarea>";
    else if (f.type === "number") input = '<input class="input" id="' + id + '" inputmode="decimal" value="' + esc(value) + '">';
    else if (f.type === "date") input = '<input class="input" id="' + id + '" type="date" value="' + esc(value.slice(0, 10)) + '">';
    else if (f.type === "time") input = '<input class="input" id="' + id + '" type="time" value="' + esc(value.slice(0, 5)) + '">';
    else input = '<input class="input" id="' + id + '" value="' + esc(value) + '">';
    return '<label class="field-row' + (f.type === "textarea" ? " field-row--full" : "") + '"><span class="field-label">' + esc(t(f.label)) + (f.required ? '<span class="req">*</span>' : "") + "</span>" + input + "</label>";
  }

  function openForm(cfg, row, reload) {
    var isEdit = !!row;
    var body = '<div class="form-grid">' + cfg.fields.map(function (f) { return fieldHtml(f, row); }).join("") + '</div><p class="modal-error" id="sch-form-error"></p>';
    var modal = root.openModal({
      title: t(isEdit ? "schEdit" : "schNew") + " · " + t(cfg.titleKey),
      size: "xl",
      body: body,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("schSave"), kind: "primary", id: "sch-form-save", onClick: async function (h, btn) {
          var err = h.body.querySelector("#sch-form-error");
          err.textContent = "";
          var payload = {};
          var missing = false;
          cfg.fields.forEach(function (f) {
            var el = h.body.querySelector("#sch-f-" + f.col);
            var v = el ? String(el.value || "").trim() : "";
            if (f.required && !v) missing = true;
            payload[f.col] = v;
          });
          if (missing) { err.textContent = t("billRequired"); return; }
          if (isEdit) payload[cfg.pk] = row[cfg.pk];
          btn.disabled = true;
          try {
            if (isEdit) await api("PUT", cfg.base, payload);
            else await api("POST", cfg.base, payload);
            root.toast(t("savedOk"), "success");
            h.close();
            await reload();
          } catch (error) { err.textContent = error.message; }
          finally { btn.disabled = false; }
        } },
      ],
    });
    return modal;
  }

  function showJsonModal(title, data) {
    var html = '<pre style="white-space:pre-wrap;word-break:break-word;max-height:60vh;overflow:auto">' + esc(JSON.stringify(data, null, 2)) + "</pre>";
    root.openModal({ title: title, size: "lg", body: html, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
  }

  function simplePage(component, cfg) {
    cfg.state = { page: 1, keyword: "" };
    var renderFn = async function (container) {
      var state = cfg.state;
      var query = "?page=" + state.page + "&pageSize=10&keyword=" + encodeURIComponent(state.keyword);
      var res = await api("GET", cfg.list + query);
      var data = (res && res.items) ? res : ((res && res.data) || {});
      var items = Array.isArray(data.items) ? data.items : (Array.isArray(data) ? data : []);
      var total = Number(data.total) || items.length;
      var pageSize = Number(data.page_size) || 10;
      var pages = Math.max(1, Math.ceil(total / pageSize));
      if (items.length === 0 && total > 0 && state.page > 1) { state.page = 1; return; }
      var reload = function () { return renderFn(container); };

      var headActions = "";
      if (can(cfg.perm + ":add")) headActions += '<button type="button" class="btn btn--primary" id="sch-add">' + esc(t("schNew")) + "</button>";
      var cols = cfg.columns;
      var tableHead = cols.map(function (c) { return "<th>" + esc(t(c.label)) + "</th>"; }).join("") + "<th>" + esc(t("schActions")) + "</th>";
      var rows = items.map(function (row) {
        var cells = cols.map(function (c) { return "<td>" + fmtCell(row[c.col]) + "</td>"; }).join("");
        var acts = "";
        if (cfg.detailAction) acts += '<button type="button" class="btn-link" data-act="' + cfg.detailAction + '" data-id="' + esc(row[cfg.pk]) + '">' + esc(t(cfg.detailKey || "schPreview")) + "</button>";
        if (can(cfg.perm + ":edit")) acts += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(row[cfg.pk]) + '">' + esc(t("schEdit")) + "</button>";
        (cfg.actions || []).forEach(function (a) {
          if (a.perm && !can(cfg.perm + ":" + a.perm)) return;
          acts += '<button type="button" class="btn-link' + (a.kind ? " btn-link--" + a.kind : "") + '" data-act="' + a.act + '" data-id="' + esc(row[cfg.pk]) + '">' + esc(t(a.label)) + "</button>";
        });
        if (can(cfg.perm + ":remove")) acts += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(row[cfg.pk]) + '">' + esc(t("delete")) + "</button>";
        return "<tr>" + cells + '<td class="actions-cell">' + acts + "</td></tr>";
      }).join("");
      if (!rows) rows = '<tr><td colspan="' + (cols.length + 1) + '" class="empty">' + esc(t("schNoData")) + "</td></tr>";

      container.innerHTML =
        '<div class="page-head"><div><h1>' + esc(t(cfg.titleKey)) + "</h1><p>" + esc(t(cfg.descKey)) + "</p></div>" +
        (headActions ? '<div class="page-head-actions">' + headActions + "</div>" : "") + "</div>" +
        '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
        '<input class="input input--search" id="sch-search" value="' + esc(state.keyword) + '" placeholder="' + esc(t("search")) + '">' +
        '<button type="button" class="btn" id="sch-search-btn">' + esc(t("search")) + "</button>" +
        '<button type="button" class="btn" id="sch-reset-btn">' + esc(t("reset")) + "</button></div>" +
        '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
        '<div class="table-wrap"><table><thead><tr>' + tableHead + "</tr></thead><tbody>" + rows + "</tbody></table></div>" +
        '<div class="pager"><span>' + esc(t("totalRecords", { n: total })) + '</span><div class="pager-group">' +
        '<button type="button" class="btn btn--sm" id="sch-prev"' + (state.page <= 1 ? " disabled" : "") + '>' + esc(t("prev")) + "</button>" +
        "<span>" + esc(t("pageInfo", { page: state.page, pages: pages })) + "</span>" +
        '<button type="button" class="btn btn--sm" id="sch-next"' + (state.page >= pages ? " disabled" : "") + '>' + esc(t("next")) + "</button>" +
        "</div></div></section>";

      var input = container.querySelector("#sch-search");
      var doSearch = function () { state.keyword = input.value.trim(); state.page = 1; reload(); };
      container.querySelector("#sch-search-btn").addEventListener("click", doSearch);
      input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
      container.querySelector("#sch-reset-btn").addEventListener("click", function () { state.keyword = ""; state.page = 1; reload(); });
      container.querySelector("#sch-prev").addEventListener("click", function () { if (state.page > 1) { state.page -= 1; reload(); } });
      container.querySelector("#sch-next").addEventListener("click", function () { if (state.page < pages) { state.page += 1; reload(); } });
      var addBtn = container.querySelector("#sch-add");
      if (addBtn) addBtn.addEventListener("click", function () { openForm(cfg, null, reload); });
      var byId = {};
      items.forEach(function (r) { byId[String(r[cfg.pk])] = r; });
      Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (btn) {
        btn.addEventListener("click", async function () {
          var act = btn.getAttribute("data-act");
          var id = btn.getAttribute("data-id");
          var row = byId[String(id)];
          if (!row) return;
          if (act === "edit") { openForm(cfg, row, reload); return; }
          if (act === "delete") {
            var ok = await root.confirm(t("confirmDeleteRecord"), t("delete"), true);
            if (!ok) return;
            try { await api("DELETE", cfg.base + "/" + encodeURIComponent(id)); root.toast(t("recordDeleted"), "success"); await reload(); }
            catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
            return;
          }
          if (cfg.handlers && cfg.handlers[act]) {
            try { await cfg.handlers[act](row, reload); }
            catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
          }
        });
      });
    };
    root.registerPage(component, renderFn);
  }

  // 1) 排班计划
  simplePage("sch/plan/index", {
    titleKey: "schPlanTitle", descKey: "schPlanDesc", perm: "sch:plan",
    list: "/api/v1/erp/sch/plan/list", base: "/api/v1/erp/sch/plan", pk: "plan_id",
    columns: [{ col: "plan_code", label: "schPlanCode" }, { col: "plan_name", label: "schPlanName" }, { col: "start_date", label: "schStartDate" }, { col: "end_date", label: "schEndDate" }, { col: "period_type", label: "schPeriodType" }, { col: "status", label: "schStatus" }, { col: "schedule_count", label: "schScheduleCount" }],
    fields: [
      { col: "plan_code", label: "schPlanCode", required: true },
      { col: "plan_name", label: "schPlanName", required: true },
      { col: "start_date", label: "schStartDate", type: "date", required: true },
      { col: "end_date", label: "schEndDate", type: "date", required: true },
      { col: "period_type", label: "schPeriodType" },
      { col: "rotation_type", label: "schRotationType", type: "number" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    detailAction: "matrix", detailKey: "schMatrix",
    actions: [
      { act: "preview", label: "schPreview", perm: "preview" },
      { act: "publish", label: "schPublish", perm: "publish" },
      { act: "close", label: "schClose", perm: "close", kind: "danger" }
    ],
    handlers: {
      matrix: async function (row) { var res = await api("GET", "/api/v1/erp/sch/plan/" + row.plan_id + "/matrix"); showJsonModal(t("schMatrix"), res.data || res); },
      preview: async function (row) { var res = await api("POST", "/api/v1/erp/sch/plan/" + row.plan_id + "/preview", {}); showJsonModal(t("schPreview"), res.data || res); },
      publish: async function (row, reload) { await api("POST", "/api/v1/erp/sch/plan/" + row.plan_id + "/publish", {}); root.toast(t("savedOk"), "success"); await reload(); },
      close: async function (row, reload) { await api("POST", "/api/v1/erp/sch/plan/" + row.plan_id + "/close", {}); root.toast(t("savedOk"), "success"); await reload(); }
    }
  });

  // 2) 员工排班
  simplePage("sch/employee-schedule/index", {
    titleKey: "schEmpTitle", descKey: "schEmpDesc", perm: "sch:employeeSchedule",
    list: "/api/v1/erp/sch/employeeSchedule/list", base: "/api/v1/erp/sch/employeeSchedule", pk: "schedule_id",
    columns: [{ col: "plan_id", label: "schPlanRef" }, { col: "worker_name", label: "schWorkerName" }, { col: "team_name", label: "schTeamName" }, { col: "shift_name", label: "schShiftName" }, { col: "scheduled_date", label: "schScheduledDate" }, { col: "schedule_status", label: "schScheduleStatus" }],
    fields: [
      { col: "plan_id", label: "schPlanRef", type: "number", required: true },
      { col: "worker_id", label: "schWorkerId", type: "number", required: true },
      { col: "worker_name", label: "schWorkerName" },
      { col: "team_id", label: "schTeamId", type: "number" },
      { col: "team_name", label: "schTeamName" },
      { col: "shift_id", label: "schShiftId", type: "number" },
      { col: "shift_name", label: "schShiftName" },
      { col: "scheduled_date", label: "schScheduledDate", type: "date", required: true },
      { col: "schedule_status", label: "schScheduleStatus" },
      { col: "is_working_day", label: "schIsWorkingDay", type: "number" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    actions: [{ act: "generate", label: "schGenerate", perm: "generate" }],
    handlers: {
      generate: async function (row) {
        var planId = window.prompt(t("schPlanRef"), row.plan_id || "");
        if (!planId) return;
        var res = await api("POST", "/api/v1/erp/sch/employeeSchedule/generate", { planId: planId });
        showJsonModal(t("schGenerate"), res.data || res);
      }
    }
  });

  // 3) 考勤记录
  simplePage("sch/attendance/index", {
    titleKey: "schAttTitle", descKey: "schAttDesc", perm: "sch:attendance",
    list: "/api/v1/erp/sch/attendance/list", base: "/api/v1/erp/sch/attendance", pk: "attendance_id",
    columns: [{ col: "worker_name", label: "schWorkerName" }, { col: "record_date", label: "schRecordDate" }, { col: "clock_in_time", label: "schClockIn" }, { col: "clock_out_time", label: "schClockOut" }, { col: "late_minutes", label: "schLateMinutes" }, { col: "attendance_status", label: "schAttStatus" }, { col: "face_verify_status", label: "schFaceStatus" }],
    fields: [
      { col: "worker_id", label: "schWorkerId", type: "number", required: true },
      { col: "worker_name", label: "schWorkerName" },
      { col: "record_date", label: "schRecordDate", type: "date", required: true },
      { col: "clock_in_time", label: "schClockIn", type: "text" },
      { col: "clock_out_time", label: "schClockOut", type: "text" },
      { col: "late_minutes", label: "schLateMinutes", type: "number" },
      { col: "leave_early_minutes", label: "schLeaveEarly", type: "number" },
      { col: "overtime_hours", label: "schOvertime", type: "number" },
      { col: "attendance_status", label: "schAttStatus" },
      { col: "source_type", label: "schSourceType" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    actions: [
      { act: "pass", label: "schFacePass", perm: "mark" },
      { act: "proxy", label: "schFaceProxy", perm: "mark" }
    ],
    handlers: {
      pass: async function (row, reload) { await api("PUT", "/api/v1/erp/sch/attendance/" + row.attendance_id + "/face/mark-pass", {}); root.toast(t("savedOk"), "success"); await reload(); },
      proxy: async function (row, reload) { await api("PUT", "/api/v1/erp/sch/attendance/" + row.attendance_id + "/face/mark-proxy", {}); root.toast(t("savedOk"), "success"); await reload(); }
    }
  });

  // 4) 班次设置
  simplePage("sch/shift/index", {
    titleKey: "schShiftTitle", descKey: "schShiftDesc", perm: "sch:shift",
    list: "/api/v1/erp/sch/shift/list", base: "/api/v1/erp/sch/shift", pk: "shift_id",
    columns: [{ col: "shift_code", label: "schShiftCode" }, { col: "shift_name", label: "schShiftName" }, { col: "start_time", label: "schStartTime" }, { col: "end_time", label: "schEndTime" }, { col: "work_hours", label: "schWorkHours" }, { col: "shift_category", label: "schShiftCategory" }, { col: "color", label: "schColor" }],
    fields: [
      { col: "shift_code", label: "schShiftCode", required: true },
      { col: "shift_name", label: "schShiftName", required: true },
      { col: "plan_id", label: "schPlanRef", type: "number" },
      { col: "start_time", label: "schStartTime", type: "time" },
      { col: "end_time", label: "schEndTime", type: "time" },
      { col: "work_hours", label: "schWorkHours", type: "number" },
      { col: "is_cross_day", label: "schIsCrossDay", type: "number" },
      { col: "rest_start_time", label: "schRestStart", type: "time" },
      { col: "rest_end_time", label: "schRestEnd", type: "time" },
      { col: "shift_category", label: "schShiftCategory" },
      { col: "color", label: "schColor" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ]
  });

  // 5) 班组管理
  simplePage("sch/team/index", {
    titleKey: "schTeamTitle", descKey: "schTeamDesc", perm: "sch:team",
    list: "/api/v1/erp/sch/team/list", base: "/api/v1/erp/sch/team", pk: "team_id",
    columns: [{ col: "team_code", label: "schTeamCode" }, { col: "team_name", label: "schTeamName" }, { col: "team_category", label: "schTeamCategory" }, { col: "workshop_name", label: "schWorkshopName" }, { col: "leader_name", label: "schLeaderName" }, { col: "member_count", label: "schMemberCount" }],
    fields: [
      { col: "team_code", label: "schTeamCode", required: true },
      { col: "team_name", label: "schTeamName", required: true },
      { col: "team_category", label: "schTeamCategory" },
      { col: "workshop_id", label: "schWorkshopId", type: "number" },
      { col: "workshop_name", label: "schWorkshopName" },
      { col: "leader_id", label: "schUserId", type: "number" },
      { col: "leader_name", label: "schLeaderName" },
      { col: "member_count", label: "schMemberCount", type: "number" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    actions: [{ act: "overlap", label: "schOverlap", perm: "overlap" }],
    handlers: {
      overlap: async function (row) { var res = await api("GET", "/api/v1/erp/sch/team/" + row.team_id + "/overlap"); showJsonModal(t("schOverlap"), res.data || res); }
    }
  });

  // 6) 节假日管理
  simplePage("sch/holiday/index", {
    titleKey: "schHolidayTitle", descKey: "schHolidayDesc", perm: "sch:holiday",
    list: "/api/v1/erp/sch/holiday/list", base: "/api/v1/erp/sch/holiday", pk: "holiday_id",
    columns: [{ col: "holiday_date", label: "schHolidayDate" }, { col: "holiday_name", label: "schHolidayName" }, { col: "holiday_type", label: "schHolidayType" }, { col: "year", label: "schYear" }, { col: "is_working_day", label: "schIsWorkingDay" }],
    fields: [
      { col: "holiday_date", label: "schHolidayDate", type: "date", required: true },
      { col: "holiday_name", label: "schHolidayName", required: true },
      { col: "holiday_type", label: "schHolidayType" },
      { col: "year", label: "schYear", type: "number" },
      { col: "is_working_day", label: "schIsWorkingDay", type: "number" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    actions: [{ act: "batch", label: "schBatch", perm: "batch" }],
    handlers: {
      batch: async function (row) {
        var start = window.prompt(t("schStartDate"), row.holiday_date ? String(row.holiday_date).slice(0, 10) : "");
        var end = window.prompt(t("schEndDate"), start || "");
        var name = window.prompt(t("schHolidayName"), row.holiday_name || "节假日");
        if (!start || !end || !name) return;
        var items = [], d = new Date(start + "T00:00:00"), last = new Date(end + "T00:00:00");
        while (!isNaN(d) && d <= last && items.length < 366) {
          var iso = d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
          items.push({ holidayDate: iso, holidayName: name, holidayType: "HOLIDAY", year: d.getFullYear(), isWorkingDay: 0 });
          d.setDate(d.getDate() + 1);
        }
        if (!items.length) return;
        var res = await api("POST", "/api/v1/erp/sch/holiday/batch", { items: items });
        showJsonModal(t("schBatch"), res.data || res);
      }
    }
  });

  // 7) 打卡规则
  simplePage("sch/punch-rule/index", {
    titleKey: "schPunchTitle", descKey: "schPunchDesc", perm: "sch:punchRule",
    list: "/api/v1/erp/sch/punchRule/list", base: "/api/v1/erp/sch/punchRule", pk: "rule_id",
    columns: [{ col: "rule_name", label: "schRuleName" }, { col: "shift_name", label: "schShiftName" }, { col: "work_start_time", label: "schWorkStart" }, { col: "work_end_time", label: "schWorkEnd" }, { col: "location_radius", label: "schLocationRadius" }, { col: "is_enabled", label: "schEnabled" }],
    fields: [
      { col: "rule_name", label: "schRuleName", required: true },
      { col: "shift_id", label: "schShiftId", type: "number" },
      { col: "shift_name", label: "schShiftName" },
      { col: "work_start_time", label: "schWorkStart", type: "time" },
      { col: "work_end_time", label: "schWorkEnd", type: "time" },
      { col: "location_radius", label: "schLocationRadius", type: "number" },
      { col: "location_address", label: "schLocationAddress" },
      { col: "is_enabled", label: "schEnabled", type: "number" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    actions: [{ act: "preview", label: "schPreview", perm: "preview" }],
    handlers: {
      preview: async function (row) { var res = await api("POST", "/api/v1/erp/sch/punchRule/preview", row); showJsonModal(t("schPreview"), res.data || res); }
    }
  });

  // 8) 员工档案
  simplePage("sch/worker/index", {
    titleKey: "schWorkerTitle", descKey: "schWorkerDesc", perm: "sch:worker",
    list: "/api/v1/erp/sch/worker/list", base: "/api/v1/erp/sch/worker", pk: "worker_id",
    columns: [{ col: "user_name", label: "schUserName" }, { col: "worker_code", label: "schWorkerCode" }, { col: "workshop_name", label: "schWorkshopName" }, { col: "work_category", label: "schWorkCategory" }, { col: "skill_level", label: "schSkillLevel" }, { col: "work_status", label: "schWorkStatus" }],
    fields: [
      { col: "user_id", label: "schUserId", type: "number", required: true },
      { col: "user_name", label: "schUserName", required: true },
      { col: "worker_code", label: "schWorkerCode" },
      { col: "dept_id", label: "schDeptId", type: "number" },
      { col: "workshop_id", label: "schWorkshopId", type: "number" },
      { col: "workshop_name", label: "schWorkshopName" },
      { col: "phonenumber", label: "schPhone" },
      { col: "work_category", label: "schWorkCategory" },
      { col: "skill_level", label: "schSkillLevel" },
      { col: "work_status", label: "schWorkStatus" },
      { col: "entry_date", label: "schEntryDate", type: "date" },
      { col: "labor_rate", label: "schLaborRate", type: "number" },
      { col: "remark", label: "schRemark", type: "textarea" }
    ],
    actions: [{ act: "certs", label: "schCerts", perm: "cert" }],
    handlers: {
      certs: async function (row) {
        var res = await api("GET", "/api/v1/erp/sch/worker/" + row.worker_id + "/qualifications");
        var d = res.data || res;
        showJsonModal(t("schCerts"), d);
      }
    }
  });

  // 9) 请假与补卡（请假列表 + 外勤/补卡申请）
  var renderApplyFn = async function (container) {
    var state = root.__schApplyState || (root.__schApplyState = { page: 1, keyword: "" });
    var res = await api("GET", "/api/v1/erp/sch/apply/list?page=" + state.page + "&pageSize=10&keyword=" + encodeURIComponent(state.keyword));
    var data = res.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || items.length;
    var reload = async function () { return renderApplyFn(container); };

    var rows = items.map(function (r) {
      var actions = "";
      if (can("sch:apply:approve")) {
        actions += '<button type="button" class="btn-link" data-apply-approve="' + esc(r.id) + '" data-status="APPROVED">' + esc(t("schApprove")) + "</button>";
        actions += '<button type="button" class="btn-link btn-link--danger" data-apply-approve="' + esc(r.id) + '" data-status="REJECTED">' + esc(t("schReject")) + "</button>";
      }
      return "<tr><td>" + esc(val(r.no)) + "</td><td>" + esc(val(r.worker_name)) + "</td><td>" + esc(val(r.apply_type)) + "</td><td>" + esc(val(r.start_date)) + "</td><td>" + esc(val(r.end_date)) + "</td><td>" + esc(val(r.duration_days)) + "</td><td><span class=\"tag tag--muted\">" + esc(val(r.status)) + "</span></td><td class=\"actions-cell\">" + actions + "</td></tr>";
    }).join("");
    if (!rows) rows = '<tr><td colspan="8" class="empty">' + esc(t("schNoData")) + "</td></tr>";

    var buttons = "";
    if (can("sch:apply:add")) {
      buttons = '<button type="button" class="btn btn--primary" id="sch-apply-leave">' + esc(t("schApplyLeave")) + "</button>" +
        '<button type="button" class="btn" id="sch-apply-outdoor">' + esc(t("schApplyOutdoor")) + "</button>" +
        '<button type="button" class="btn" id="sch-apply-supplement">' + esc(t("schApplySupplement")) + "</button>";
    }
    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(t("schApplyTitle")) + "</h1><p>" + esc(t("schApplyDesc")) + "</p></div><div class=\"page-head-actions\">" + buttons + "</div></div>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="sch-apply-search" value="' + esc(state.keyword) + '" placeholder="' + esc(t("search")) + '">' +
      '<button type="button" class="btn" id="sch-apply-search-btn">' + esc(t("search")) + '</button></div></div>' +
      '<div class="table-wrap"><table><thead><tr><th>编号</th><th>' + esc(t("schWorkerName")) + "</th><th>" + esc(t("schApplyType")) + "</th><th>" + esc(t("schStartDate")) + "</th><th>" + esc(t("schEndDate")) + "</th><th>" + esc(t("schDurationDays")) + "</th><th>" + esc(t("schStatus")) + "</th><th>" + esc(t("schActions")) + "</th></tr></thead><tbody>" + rows + "</tbody></table></div>" +
      '<div class="pager"><span>' + esc(t("totalRecords", { n: total })) + "</span></div></section>";

    var input = container.querySelector("#sch-apply-search");
    var doSearch = function () { state.keyword = input.value.trim(); state.page = 1; reload(); };
    container.querySelector("#sch-apply-search-btn").addEventListener("click", doSearch);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    Array.prototype.forEach.call(container.querySelectorAll("[data-apply-approve]"), function (btn) {
      btn.addEventListener("click", async function () {
        var id = btn.getAttribute("data-apply-approve");
        var status = btn.getAttribute("data-status");
        try { await api("POST", "/api/v1/erp/sch/apply/leave/" + id + "/" + (status === "APPROVED" ? "approve" : "reject"), { status: status }); }
        catch (e) { await api("POST", "/api/v1/erp/sch/apply/leave", { id: id, status: status }).catch(function () {}); }
        root.toast(t("savedOk"), "success"); await reload();
      });
    });
    var leaveBtn = container.querySelector("#sch-apply-leave");
    if (leaveBtn) leaveBtn.addEventListener("click", function () {
      var body = '<div class="form-grid">' +
        fieldHtml({ col: "worker_name", label: "schWorkerName", required: true }) +
        fieldHtml({ col: "worker_id", label: "schWorkerId", type: "number", required: true }) +
        fieldHtml({ col: "leave_type", label: "schLeaveType", required: true }) +
        fieldHtml({ col: "start_date", label: "schStartDate", type: "date", required: true }) +
        fieldHtml({ col: "end_date", label: "schEndDate", type: "date", required: true }) +
        fieldHtml({ col: "duration_days", label: "schDurationDays", type: "number", required: true }) +
        fieldHtml({ col: "reason", label: "schReason", type: "textarea" }) + '</div><p class="modal-error" id="sch-apply-error"></p>';
      root.openModal({ title: t("schApplyLeave"), size: "lg", body: body, footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("schSave"), kind: "primary", onClick: async function (h, btn) {
          var g = function (id) { var el = h.body.querySelector("#sch-f-" + id); return el ? el.value.trim() : ""; };
          var payload = { workerId: g("worker_id"), workerName: g("worker_name"), leaveType: g("leave_type"), startDate: g("start_date"), endDate: g("end_date"), durationDays: g("duration_days"), reason: g("reason") };
          btn.disabled = true;
          try { await api("POST", "/api/v1/erp/sch/apply/leave", payload); root.toast(t("savedOk"), "success"); h.close(); await reload(); }
          catch (e) { h.body.querySelector("#sch-apply-error").textContent = e.message; } finally { btn.disabled = false; }
        } }
      ] });
    });
    var outBtn = container.querySelector("#sch-apply-outdoor");
    if (outBtn) outBtn.addEventListener("click", function () {
      var body = '<div class="form-grid">' +
        fieldHtml({ col: "worker_name", label: "schWorkerName", required: true }) +
        fieldHtml({ col: "worker_id", label: "schWorkerId", type: "number", required: true }) +
        fieldHtml({ col: "punch_time", label: "schPunchTime" }) +
        fieldHtml({ col: "address", label: "schAddress" }) +
        fieldHtml({ col: "customer_name", label: "schCustomerName" }) +
        fieldHtml({ col: "reason", label: "schReason", type: "textarea" }) + '</div><p class="modal-error" id="sch-apply-error"></p>';
      root.openModal({ title: t("schApplyOutdoor"), size: "lg", body: body, footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("schSave"), kind: "primary", onClick: async function (h, btn) {
          var g = function (id) { var el = h.body.querySelector("#sch-f-" + id); return el ? el.value.trim() : ""; };
          var payload = { workerId: g("worker_id"), workerName: g("worker_name"), punchTime: g("punch_time") || undefined, address: g("address"), customerName: g("customer_name"), reason: g("reason") };
          btn.disabled = true;
          try { await api("POST", "/api/v1/erp/sch/apply/outdoor", payload); root.toast(t("savedOk"), "success"); h.close(); await reload(); }
          catch (e) { h.body.querySelector("#sch-apply-error").textContent = e.message; } finally { btn.disabled = false; }
        } }
      ] });
    });
    var supBtn = container.querySelector("#sch-apply-supplement");
    if (supBtn) supBtn.addEventListener("click", function () {
      var body = '<div class="form-grid">' +
        fieldHtml({ col: "worker_name", label: "schWorkerName", required: true }) +
        fieldHtml({ col: "worker_id", label: "schWorkerId", type: "number", required: true }) +
        fieldHtml({ col: "apply_date", label: "schApplyDate", type: "date", required: true }) +
        fieldHtml({ col: "apply_type", label: "schApplyType" }) +
        fieldHtml({ col: "reason", label: "schReason", type: "textarea" }) + '</div><p class="modal-error" id="sch-apply-error"></p>';
      root.openModal({ title: t("schApplySupplement"), size: "lg", body: body, footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("schSave"), kind: "primary", onClick: async function (h, btn) {
          var g = function (id) { var el = h.body.querySelector("#sch-f-" + id); return el ? el.value.trim() : ""; };
          var payload = { workerId: g("worker_id"), workerName: g("worker_name"), applyDate: g("apply_date"), applyType: g("apply_type"), reason: g("reason") };
          btn.disabled = true;
          try { await api("POST", "/api/v1/erp/sch/apply/supplement", payload); root.toast(t("savedOk"), "success"); h.close(); await reload(); }
          catch (e) { h.body.querySelector("#sch-apply-error").textContent = e.message; } finally { btn.disabled = false; }
        } }
      ] });
    });
  };
  root.registerPage("sch/apply/index", renderApplyFn);
})();
