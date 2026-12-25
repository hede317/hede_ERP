/* hede_ERP 专用交互页面：AI 工作流 / 流程看板 / 报表运行 / 追溯时间线 / 系统总览 */
(function (root) {
  "use strict";
  var esc = root.escapeHtml;
  var i18n = root.i18n;
  var st = function (key, vars) { return i18n.t(key, vars); };

  var LOC = ["zh", "en", "pt", "fr", "ur", "bn"];
  var SP_TEXTS = {
    spRefresh: ["刷新", "Refresh", "Atualizar", "Actualiser", "تازہ کریں", "রিফ্রেশ"],
    spTableView: ["表格视图", "Table View", "Visão de Tabela", "Vue tableau", "ٹیبل ویو", "টেবিল ভিউ"],
    spLoadFailed: ["加载失败：", "Failed to load: ", "Falha ao carregar: ", "Échec du chargement : ", "لوڈ نہیں ہوا: ", "লোড ব্যর্থ: "],
    spRefreshFailed: ["刷新失败：", "Refresh failed: ", "Falha ao atualizar: ", "Échec de l'actualisation : ", "تازہ کرنے میں ناکامی: ", "রিফ্রেশ ব্যর্থ: "],
    spQueryFailed: ["查询失败：", "Query failed: ", "Falha na consulta: ", "Échec de la requête : ", "تلاش ناکام: ", "অনুসন্ধান ব্যর্থ: "],
    spSubmitFailed: ["提交失败：", "Submit failed: ", "Falha ao enviar: ", "Échec de l'envoi : ", "جمع کرانے میں ناکامی: ", "জমা দিতে ব্যর্থ: "],
    spAiFlowTitle: ["AI 工作流", "AI Workflow", "Fluxo de IA", "Flux IA", "AI ورک فلو", "AI কর্মপ্রবাহ"],
    spAiFlowDesc: ["流程定义结构可视化与运行实例查看；可切换表格视图维护原始字段。", "Visualize flow definitions and inspect run instances; switch to Table View to maintain raw fields.", "Visualize definições de fluxo e instâncias de execução; use a Visão de Tabela para manter os campos brutos.", "Visualisez les définitions de flux et les instances d'exécution ; passez en vue tableau pour gérer les champs bruts.", "فلو تعریفیں اور رن مثالوں کا مشاہدہ کریں؛ خام فیلڈز کے لیے ٹیبل ویو استعمال کریں۔", "ফ্লো সংজ্ঞা ও রান দৃষ্টান্ত দেখুন; কাঁচা ক্ষেত্র পরিচালনার জন্য টেবিল ভিউ ব্যবহার করুন।"],
    spFlowDefs: ["流程定义 ({n})", "Flow Definitions ({n})", "Definições de Fluxo ({n})", "Définitions de flux ({n})", "فلو تعریفیں ({n})", "ফ্লো সংজ্ঞা ({n})"],
    spFlowInstances: ["运行实例 ({n})", "Run Instances ({n})", "Instâncias de Execução ({n})", "Instances d'exécution ({n})", "رن مثالیں ({n})", "রান দৃষ্টান্ত ({n})"],
    spNoFlowDefs: ["暂无 AI 工作流定义，可切换到表格视图新增。", "No AI workflow definitions yet. Switch to Table View to add one.", "Nenhuma definição de fluxo de IA. Use a Visão de Tabela para adicionar.", "Aucune définition de flux IA. Passez en vue tableau pour en ajouter.", "ابھی AI ورک فلو تعریفیں نہیں۔ ٹیبل ویو سے اضافہ کریں۔", "এখনো AI ওয়ার্কফ্লো সংজ্ঞা নেই। টেবিল ভিউ থেকে যোগ করুন।"],
    spFlowN: ["流程 #{id}", "Flow #{id}", "Fluxo #{id}", "Flux #{id}", "فلو #{id}", "ফ্লো #{id}"],
    spNodeN: ["节点 {n}", "Node {n}", "Nó {n}", "Nœud {n}", "نوڈ {n}", "নোড {n}"],
    spEdges: ["连线：", "Edges: ", "Conexões: ", "Liens : ", "کنکشن: ", "সংযোগ: "],
    spEdgeSep: ["；", "; ", "; ", " ; ", "؛ ", "; "],
    spNoNodeStruct: ["当前定义未包含 nodes/steps 结构，下面显示原始配置。", "This definition has no nodes/steps structure; raw configuration is shown below.", "Esta definição não contém estrutura nodes/steps; a configuração bruta é exibida abaixo.", "Cette définition ne contient pas de structure nodes/steps ; la configuration brute est affichée ci-dessous.", "اس تعریف میں nodes/steps ڈھانچہ نہیں؛ نیچے خام کنفگ دکھایا گیا ہے۔", "এই সংজ্ঞায় nodes/steps গঠন নেই; নিচে কাঁচা কনফিগ দেখানো হয়েছে।"],
    spNoInstances: ["暂无运行实例。", "No run instances yet.", "Nenhuma instância de execução.", "Aucune instance d'exécution.", "ابھی کوئی رن مثال نہیں۔", "এখনো কোনো রান দৃষ্টান্ত নেই।"],
    spInstId: ["实例ID", "Instance ID", "ID da Instância", "ID instance", "مثال آئی ڈی", "দৃষ্টান্ত আইডি"],
    spFlow: ["流程", "Flow", "Fluxo", "Flux", "فلو", "ফ্লো"],
    spStartTime: ["开始时间", "Start Time", "Hora de Início", "Heure de début", "آغاز وقت", "শুরুর সময়"],
    spEndTime: ["结束时间", "End Time", "Hora de Fim", "Heure de fin", "اختتام وقت", "শেষ সময়"],
    spInputOutput: ["输入/输出", "Input/Output", "Entrada/Saída", "Entrée/Sortie", "ان پٹ/آؤٹ پٹ", "ইনপুট/আউটপুট"],
    spInstanceDetail: ["实例详情 #", "Instance Details #", "Detalhes da Instância #", "Détails de l'instance #", "مثال تفصیلات #", "দৃষ্টান্ত বিবরণ #"],
    spWfTitle: ["流程任务", "Workflow Tasks", "Tarefas de Fluxo", "Tâches de workflow", "ورک فلو ٹاسک", "কর্মপ্রবাহ কাজ"],
    spWfDesc: ["按状态分泳道查看流程任务，支持认领、通过、驳回和关键字过滤。", "View workflow tasks in status lanes with claim, approve, reject and keyword filter.", "Veja tarefas por estado com assumir, aprovar, rejeitar e filtro por palavra-chave.", "Consultez les tâches par statut avec prise en charge, approbation, rejet et filtre par mot-clé.", "اسٹیٹ کے مطابق ٹاسک دیکھیں؛ دعویٰ، منظوری، مسترد اور فلٹر دستیاب ہے۔", "অবস্থা অনুযায়ী কাজ দেখুন; দাবি, অনুমোদন, প্রত্যাখ্যান ও কীওয়ার্ড ফিল্টারসহ।"],
    spWfSearchPlaceholder: ["搜索任务名 / 办理人 / 节点", "Search task / assignee / node", "Pesquisar tarefa / responsável / nó", "Rechercher tâche / responsable / nœud", "ٹاسک / ذمہ دار / نوڈ تلاش کریں", "কাজ / দায়িত্বপ্রাপ্ত / নোড খুঁজুন"],
    spWfTotal: ["共 {shown} / {total} 条任务", "{shown} / {total} tasks", "{shown} / {total} tarefas", "{shown} / {total} tâches", "کل {shown} / {total} ٹاسک", "মোট {shown} / {total}টি কাজ"],
    spWfEmpty: ["暂无任务", "No tasks", "Nenhuma tarefa", "Aucune tâche", "کوئی ٹاسک نہیں", "কোনো কাজ নেই"],
    spWfUntitled: ["未命名任务", "Untitled Task", "Tarefa sem título", "Tâche sans titre", "بے عنوان ٹاسک", "শিরোনামহীন কাজ"],
    spWfInstanceNode: ["实例 #{inst} · 节点 {node}", "Instance #{inst} · Node {node}", "Instância #{inst} · Nó {node}", "Instance #{inst} · Nœud {node}", "مثال #{inst} · نوڈ {node}", "দৃষ্টান্ত #{inst} · নোড {node}"],
    spWfAssignee: ["办理人：{name}", "Assignee: {name}", "Responsável: {name}", "Responsable : {name}", "ذمہ دار: {name}", "দায়িত্বপ্রাপ্ত: {name}"],
    spWfUnassigned: ["未分配", "Unassigned", "Não atribuído", "Non attribué", "غیر مختص", "নির্ধারিত নয়"],
    spWfDecision: ["决定：{value}", "Decision: {value}", "Decisão: {value}", "Décision : {value}", "فیصلہ: {value}", "সিদ্ধান্ত: {value}"],
    spWfCreated: ["创建：{time}", "Created: {time}", "Criado: {time}", "Créé : {time}", "تخلیق: {time}", "তৈরি: {time}"],
    spWfCompleted: ["完成：{time}", "Completed: {time}", "Concluído: {time}", "Terminé : {time}", "مکمل: {time}", "সম্পন্ন: {time}"],
    spClaim: ["认领", "Claim", "Assumir", "Prendre", "دعویٰ کریں", "দাবি করুন"],
    spApprove: ["通过", "Approve", "Aprovar", "Approuver", "منظور کریں", "অনুমোদন"],
    spReject: ["驳回", "Reject", "Rejeitar", "Rejeter", "مسترد کریں", "প্রত্যাখ্যান"],
    spClaimSuccess: ["已认领任务", "Task claimed", "Tarefa assumida", "Tâche prise en charge", "ٹاسک لے لیا گیا", "কাজ দাবি করা হয়েছে"],
    spClaimFailed: ["认领失败：", "Claim failed: ", "Falha ao assumir: ", "Échec de la prise en charge : ", "دعویٰ ناکام: ", "দাবি ব্যর্থ: "],
    spApproveTask: ["通过任务", "Approve Task", "Aprovar Tarefa", "Approuver la tâche", "ٹاسک منظور کریں", "কাজ অনুমোদন করুন"],
    spRejectTask: ["驳回任务", "Reject Task", "Rejeitar Tarefa", "Rejeter la tâche", "ٹاسک مسترد کریں", "কাজ প্রত্যাখ্যান করুন"],
    spCommentLabel: ["办理意见", "Comment", "Comentário", "Commentaire", "رائے", "মন্তব্য"],
    spCommentPlaceholder: ["可选：填写审批意见", "Optional: enter review comment", "Opcional: informe o parecer", "Facultatif : saisir un commentaire", "اختیاری: منظوری کا تبصرہ لکھیں", "ঐচ্ছিক: পর্যালোচনা মন্তব্য লিখুন"],
    spConfirmApprove: ["确认通过", "Confirm Approval", "Confirmar Aprovação", "Confirmer l'approbation", "منظوری کی تصدیق", "অনুমোদন নিশ্চিত করুন"],
    spConfirmReject: ["确认驳回", "Confirm Reject", "Confirmar Rejeição", "Confirmer le rejet", "مسترد کی تصدیق", "প্রত্যাখ্যান নিশ্চিত করুন"],
    spTaskApproved: ["任务已通过", "Task approved", "Tarefa aprovada", "Tâche approuvée", "ٹاسک منظور ہو گیا", "কাজ অনুমোদিত হয়েছে"],
    spTaskRejected: ["任务已驳回", "Task rejected", "Tarefa rejeitada", "Tâche rejetée", "ٹاسک مسترد ہو گیا", "কাজ প্রত্যাখ্যাত হয়েছে"],
    spReportTitle: ["报表中心", "Report Center", "Central de Relatórios", "Centre de rapports", "رپورٹ سینٹر", "প্রতিবেদন কেন্দ্র"],
    spReportDesc: ["查看报表定义、SQL/数据集草稿，提交运行任务并跟踪导出作业。", "View report definitions, SQL/dataset drafts, run reports and track export jobs.", "Veja definições, rascunhos SQL/conjunto de dados, execute relatórios e acompanhe exportações.", "Consultez définitions et brouillons SQL/jeu de données, lancez des rapports et suivez les exports.", "رپورٹ تعریفیں، SQL/ڈیٹاسیٹ ڈرافٹ دیکھیں، رپورٹ چلائیں اور ایکسپورٹ ٹریک کریں۔", "প্রতিবেদন সংজ্ঞা, SQL/ডেটাসেট খসড়া দেখুন, রিপোর্ট চালান ও এক্সপোর্ট ট্র্যাক করুন।"],
    spReportDefs: ["报表定义", "Report Definitions", "Definições de Relatório", "Définitions de rapport", "رپورٹ تعریفیں", "প্রতিবেদন সংজ্ঞা"],
    spExportJobs: ["导出任务", "Export Jobs", "Tarefas de Exportação", "Tâches d'export", "ایکسپورٹ جابز", "এক্সপোর্ট কাজ"],
    spReportN: ["报表 #{id}", "Report #{id}", "Relatório #{id}", "Rapport #{id}", "رپورٹ #{id}", "প্রতিবেদন #{id}"],
    spNoReportDefs: ["暂无报表定义，可切换到表格视图新增。", "No report definitions yet. Switch to Table View to add one.", "Nenhuma definição de relatório. Use a Visão de Tabela para adicionar.", "Aucune définition de rapport. Passez en vue tableau pour en ajouter.", "ابھی رپورٹ تعریفیں نہیں۔ ٹیبل ویو سے اضافہ کریں۔", "এখনো প্রতিবেদন সংজ্ঞা নেই। টেবিল ভিউ থেকে যোগ করুন।"],
    spRunReport: ["运行报表", "Run Report", "Executar Relatório", "Exécuter le rapport", "رپورٹ چلائیں", "রিপোর্ট চালান"],
    spCode: ["编码", "Code", "Código", "Code", "کوڈ", "কোড"],
    spStatus: ["状态", "Status", "Status", "Statut", "حالت", "অবস্থা"],
    spType: ["类型", "Type", "Tipo", "Type", "قسم", "ধরন"],
    spVersion: ["版本", "Version", "Versão", "Version", "ورژن", "সংস্করণ"],
    spNoSqlDraft: ["该定义暂无 SQL / 数据集草稿。", "This definition has no SQL / dataset draft.", "Esta definição não tem rascunho SQL / conjunto de dados.", "Cette définition n'a pas de brouillon SQL / jeu de données.", "اس تعریف میں SQL / ڈیٹاسیٹ ڈرافٹ نہیں۔", "এই সংজ্ঞায় SQL / ডেটাসেট খসড়া নেই।"],
    spQueryEmpty: ["查询结果为空", "Query returned no rows", "A consulta não retornou linhas", "La requête n'a renvoyé aucune ligne", "تلاش کا نتیجہ خالی ہے", "অনুসন্ধানের ফলাফল খালি"],
    spRunResult: ["运行结果 · #{id}", "Run Result · #{id}", "Resultado da Execução · #{id}", "Résultat d'exécution · #{id}", "رن نتیجہ · #{id}", "রান ফলাফল · #{id}"],
    spRows: ["{n} 行", "{n} rows", "{n} linhas", "{n} lignes", "{n} قطاریں", "{n}টি সারি"],
    spPreview100: ["（预览前 100 行）", " (previewing first 100 rows)", " (prévia das primeiras 100 linhas)", " (aperçu des 100 premières lignes)", " (پہلی 100 قطاریں)", " (প্রথম 100 সারি)"],
    spExportCsv: ["导出 CSV", "Export CSV", "Exportar CSV", "Exporter CSV", "CSV ایکسپورٹ کریں", "CSV এক্সপোর্ট"],
    spExportHtml: ["导出 HTML", "Export HTML", "Exportar HTML", "Exporter HTML", "HTML ایکسپورٹ کریں", "HTML এক্সপোর্ট"],
    spExportXlsx: ["导出 XLSX", "Export XLSX", "Exportar XLSX", "Exporter XLSX", "XLSX ایکسپورٹ کریں", "XLSX এক্সপোর্ট"],
    spNoColumns: ["该报表未返回列信息。", "The report returned no column information.", "O relatório não retornou colunas.", "Le rapport n'a renvoyé aucune colonne.", "رپورٹ نے کالم کی معلومات نہیں دیں۔", "রিপোর্ট কোনো কলাম তথ্য দেয়নি।"],
    spRunTitle: ["运行报表 · {name}", "Run Report · {name}", "Executar Relatório · {name}", "Exécuter le rapport · {name}", "رپورٹ چلائیں · {name}", "রিপোর্ট চালান · {name}"],
    spRunParams: ["运行参数（JSON，可留空）", "Run parameters (JSON, optional)", "Parâmetros de execução (JSON, opcional)", "Paramètres d'exécution (JSON, facultatif)", "رن پیرامیٹرز (JSON، اختیاری)", "রান প্যারামিটার (JSON, ঐচ্ছিক)"],
    spSubmitRun: ["提交运行", "Submit Run", "Executar", "Lancer", "چلائیں", "চালান"],
    spParamsInvalid: ["参数必须是合法 JSON", "Parameters must be valid JSON", "Os parâmetros devem ser JSON válido", "Les paramètres doivent être un JSON valide", "پیرامیٹرز درست JSON ہونے چاہیے", "প্যারামিটার বৈধ JSON হতে হবে"],
    spRunDone: ["运行完成：{rows} 行 / {state}", "Run completed: {rows} rows / {state}", "Execução concluída: {rows} linhas / {state}", "Exécution terminée : {rows} lignes / {state}", "رن مکمل: {rows} قطاریں / {state}", "রান সম্পন্ন: {rows} সারি / {state}"],
    spNoExports: ["暂无导出任务。", "No export jobs yet.", "Nenhuma tarefa de exportação.", "Aucune tâche d'export.", "ابھی ایکسپورٹ جابز نہیں۔", "এখনো এক্সপোর্ট কাজ নেই।"],
    spJobId: ["任务ID", "Job ID", "ID da Tarefa", "ID tâche", "جاب آئی ڈی", "কাজের আইডি"],
    spReport: ["报表", "Report", "Relatório", "Rapport", "رپورٹ", "প্রতিবেদন"],
    spFormat: ["格式", "Format", "Formato", "Format", "فارمیٹ", "ফরম্যাট"],
    spCreatedTime: ["创建时间", "Created At", "Criado Em", "Créé le", "تخلیق کا وقت", "তৈরির সময়"],
    spFile: ["文件", "File", "Arquivo", "Fichier", "فائل", "ফাইল"],
    spExportDetail: ["导出任务 #", "Export Job #", "Tarefa de Exportação #", "Tâche d'export #", "ایکسپورٹ جاب #", "এক্সপোর্ট কাজ #"],
    spDownload: ["下载", "Download", "Baixar", "Télécharger", "ڈاؤن لوڈ", "ডাউনলোড"],
    spDownloaded: ["已下载 {name}", "Downloaded {name}", "Baixado {name}", "Téléchargé {name}", "{name} ڈاؤن لوڈ ہو گئی", "{name} ডাউনলোড হয়েছে"],
    spReportFile: ["报表文件", "report file", "arquivo de relatório", "fichier de rapport", "رپورٹ فائل", "প্রতিবেদন ফাইল"],
    spDownloadFailed: ["下载失败：", "Download failed: ", "Falha no download: ", "Échec du téléchargement : ", "ڈاؤن لوڈ ناکام: ", "ডাউনলোড ব্যর্থ: "],
    spExportFailed: ["导出失败：", "Export failed: ", "Falha na exportação: ", "Échec de l'export : ", "ایکسپورٹ ناکام: ", "এক্সপোর্ট ব্যর্থ: "],
    spNoJobId: ["未返回导出任务 ID", "Export job ID was not returned", "ID da tarefa de exportação não retornado", "ID de tâche d'export non renvoyé", "ایکسپورٹ جاب آئی ڈی نہیں ملی", "এক্সপোর্ট কাজের আইডি পাওয়া যায়নি"],
    spSnTitle: ["生产序列号追溯", "Production Serial Trace", "Rastreio de Série de Produção", "Traçabilité série production", "پیداواری سیریل ٹریس", "উৎপাদন সিরিয়াল ট্রেস"],
    spSnDesc: ["按 SN 查看工单 / 流转卡 / 工序进度 / 绑定关系时间线；无生产 SN 时自动展示仓储序列号。", "View work order, flow card, process progress and binding timeline by SN; falls back to warehouse serials when no production SN exists.", "Veja ordem, cartão de fluxo, progresso e vínculos por SN; usa séries do armazém quando não há SN de produção.", "Consultez ordre, fiche de flux, avancement et liaisons par SN ; bascule sur les séries d'entrepôt sans SN de production.", "SN کے ذریعے ورک آرڈر، فلو کارڈ، عمل اور بائنڈنگ ٹائم لائن دیکھیں؛ پیداواری SN نہ ہو تو گودام سیریل دکھائیں۔", "SN দিয়ে কার্যাদেশ, ফ্লো কার্ড, ধাপ অগ্রগতি ও বাইন্ডিং টাইমলাইন দেখুন; উৎপাদন SN না থাকলে গুদাম সিরিয়াল দেখায়।"],
    spSnPlaceholder: ["输入 SN 编码 / 工单号 / 物料编码", "Enter SN / work order / material code", "Informe SN / ordem / código do material", "Saisir SN / ordre / code matière", "SN / ورک آرڈر / مواد کوڈ درج کریں", "SN / কার্যাদেশ / উপাদান কোড লিখুন"],
    spTrace: ["追溯", "Trace", "Rastrear", "Tracer", "ٹریس کریں", "ট্রেস করুন"],
    spSnMatches: ["{n} 条匹配 SN", "{n} matching serials", "{n} séries correspondentes", "{n} séries correspondantes", "{n} مماثل SN", "{n}টি মিলে যাওয়া সিরিয়াল"],
    spSnNotFound: ["未找到匹配的生产序列号。可点击“表格视图”新增或维护。", "No matching production serial found. Use Table View to add or maintain records.", "Nenhuma série de produção encontrada. Use a Visão de Tabela para adicionar.", "Aucune série de production trouvée. Utilisez la vue tableau pour ajouter.", "کوئی مماثل پیداواری سیریل نہیں ملا۔ ٹیبل ویو سے اضافہ کریں۔", "মিলে যাওয়া উৎপাদন সিরিয়াল নেই। টেবিল ভিউ থেকে যোগ করুন।"],
    spWmSnBuild: ["仓储 SN 建档", "Warehouse SN Created", "SN de Armazém Criado", "SN entrepôt créé", "گودام SN بنایا گیا", "গুদাম SN তৈরি"],
    spSnBuild: ["SN 建档", "SN Created", "SN Criado", "SN créé", "SN بنایا گیا", "SN তৈরি"],
    spWmSnDesc: ["状态 {state}，仓库 {wh}，库位 {loc}，来源单 {doc}", "Status {state}, warehouse {wh}, location {loc}, source {doc}", "Status {state}, armazém {wh}, local {loc}, origem {doc}", "Statut {state}, entrepôt {wh}, emplacement {loc}, source {doc}", "حالت {state}، گودام {wh}، لوکیشن {loc}، ذریعہ {doc}", "অবস্থা {state}, গুদাম {wh}, অবস্থান {loc}, উৎস {doc}"],
    spSnDesc: ["状态 {state}，工单 {wo}，流转卡 {card}", "Status {state}, work order {wo}, flow card {card}", "Status {state}, ordem {wo}, cartão {card}", "Statut {state}, ordre {wo}, fiche {card}", "حالت {state}، ورک آرڈر {wo}، فلو کارڈ {card}", "অবস্থা {state}, কার্যাদেশ {wo}, ফ্লো কার্ড {card}"],
    spWmSnUpdated: ["仓储 SN 最近更新", "Warehouse SN Updated", "SN de Armazém Atualizado", "SN entrepôt mis à jour", "گودام SN اپ ڈیٹ", "গুদাম SN আপডেট"],
    spWmSnUpdatedDesc: ["当前状态 {state}，批次 {batch}", "Current status {state}, batch {batch}", "Status atual {state}, lote {batch}", "Statut actuel {state}, lot {batch}", "موجودہ حالت {state}، بیچ {batch}", "বর্তমান অবস্থা {state}, ব্যাচ {batch}"],
    spStep: ["工序 {name}", "Process {name}", "Processo {name}", "Opération {name}", "عمل {name}", "ধাপ {name}"],
    spStepDesc: ["状态 {state}，操作员 {op}，良品 {good} / 不良 {defect}", "Status {state}, operator {op}, good {good} / defect {defect}", "Status {state}, operador {op}, bons {good} / defeito {defect}", "Statut {state}, opérateur {op}, bons {good} / rebuts {defect}", "حالت {state}، آپریٹر {op}، اچھے {good} / خراب {defect}", "অবস্থা {state}, অপারেটর {op}, ভালো {good} / ত্রুটিপূর্ণ {defect}"],
    spStepDone: ["工序完成 · {name}", "Process Completed · {name}", "Processo Concluído · {name}", "Opération terminée · {name}", "عمل مکمل · {name}", "ধাপ সম্পন্ন · {name}"],
    spStepDoneDesc: ["结束时间已记录，良品 {good}，不良 {defect}", "End time recorded, good {good}, defect {defect}", "Fim registrado, bons {good}, defeito {defect}", "Fin enregistrée, bons {good}, rebuts {defect}", "اختتام وقت درج، اچھے {good}، خراب {defect}", "শেষ সময় লিপিবদ্ধ, ভালো {good}, ত্রুটিপূর্ণ {defect}"],
    spSnBind: ["SN 绑定 · {action}", "SN Binding · {action}", "Vínculo SN · {action}", "Liaison SN · {action}", "SN بائنڈنگ · {action}", "SN বাইন্ডিং · {action}"],
    spSnBindDesc: ["父件 {parent} ← 子件 {child}", "Parent {parent} ← Child {child}", "Pai {parent} ← Filho {child}", "Parent {parent} ← Enfant {child}", "والد {parent} ← ذیلی {child}", "প্যারেন্ট {parent} ← চাইল্ড {child}"],
    spReason: ["原因", "Reason", "Motivo", "Motif", "وجہ", "কারণ"],
    spMaterial: ["物料", "Material", "Material", "Matériau", "مواد", "উপাদান"],
    spWarehouseLoc: ["仓库 / 库位", "Warehouse / Location", "Armazém / Local", "Entrepôt / Emplacement", "گودام / لوکیشن", "গুদাম / অবস্থান"],
    spBatch: ["批次", "Batch", "Lote", "Lot", "بیچ", "ব্যাচ"],
    spSourceDoc: ["来源单据", "Source Document", "Documento de Origem", "Document source", "ذریعہ دستاویز", "উৎস নথি"],
    spWoCard: ["工单 / 流转卡", "Work Order / Flow Card", "Ordem / Cartão de Fluxo", "Ordre / Fiche de flux", "ورک آرڈر / فلو کارڈ", "কার্যাদেশ / ফ্লো কার্ড"],
    spParentSn: ["父级 SN", "Parent SN", "SN Pai", "SN parent", "والد SN", "প্যারেন্ট SN"],
    spChildSn: ["子级 SN", "Child SN", "SN Filho", "SN enfant", "ذیلی SN", "চাইল্ড SN"],
    spChildCount: ["{n} 个", "{n}", "{n}", "{n}", "{n}", "{n}টি"],
    spCurrentStep: ["当前步序", "Current Step", "Etapa Atual", "Étape actuelle", "موجودہ مرحلہ", "বর্তমান ধাপ"],
    spTimeline: ["追溯时间线", "Trace Timeline", "Linha do Tempo", "Chronologie de traçabilité", "ٹریس ٹائم لائن", "ট্রেস টাইমলাইন"],
    spNoTimeline: ["暂无可展示的工序/绑定时间线数据。", "No process or binding timeline data to display.", "Sem dados de processo ou vínculo para exibir.", "Aucune donnée de processus ou de liaison à afficher.", "دکھانے کے لیے عمل/بائنڈنگ ٹائم لائن ڈیٹا نہیں۔", "দেখানোর জন্য ধাপ/বাইন্ডিং টাইমলাইন ডেটা নেই।"],
    spChildSnTitle: ["下级 SN", "Child Serials", "SNs Filhos", "SN enfants", "ذیلی SN", "চাইল্ড সিরিয়াল"],
    spSysTitle: ["系统信息", "System Information", "Informações do Sistema", "Informations système", "سسٹم معلومات", "সিস্টেম তথ্য"],
    spSysDesc: ["运行状态、缓存、在线用户与数据规模总览；检查时间 {time}。", "Overview of runtime status, cache, online users and data scale; checked at {time}.", "Visão geral de status, cache, usuários online e volume de dados; verificado em {time}.", "Vue d'ensemble de l'état, du cache, des utilisateurs en ligne et du volume de données ; vérifié à {time}.", "رنٹائم حالت، کیش، آن لائن صارفین اور ڈیٹا کا جائزہ؛ وقت {time}۔", "রানটাইম অবস্থা, ক্যাশ, অনলাইন ব্যবহারকারী ও ডেটার পরিমাণ; যাচাইয়ের সময় {time}।"],
    spCacheMgmt: ["缓存管理", "Cache Management", "Gerenciamento de Cache", "Gestion du cache", "کیش مینجمنٹ", "ক্যাশ ব্যবস্থাপনা"],
    spUserMgmt: ["用户管理", "User Management", "Gerenciamento de Usuários", "Gestion des utilisateurs", "یوزر مینجمنٹ", "ব্যবহারকারী ব্যবস্থাপনা"],
    spBackendService: ["后端服务", "Backend Service", "Serviço de Backend", "Service backend", "بیک اینڈ سروس", "ব্যাকএন্ড সেবা"],
    spRunningOk: ["运行正常", "Running Normally", "Operando Normalmente", "Fonctionnement normal", "معمول کے مطابق چل رہا ہے", "স্বাভাবিক চলছে"],
    spRedisKeys: ["Redis 键数量", "Redis Keys", "Chaves Redis", "Clés Redis", "Redis کیز", "Redis কী"],
    spRedisHint: ["缓存键（含会话与字典缓存）", "Cache keys (sessions and dictionary cache)", "Chaves de cache (sessões e dicionário)", "Clés de cache (sessions et dictionnaire)", "کیش کیز (سیشن اور ڈکشنری کیش)", "ক্যাশ কী (সেশন ও অভিধান ক্যাশ)"],
    spOnlineUsers: ["在线用户", "Online Users", "Usuários Online", "Utilisateurs en ligne", "آن لائن صارفین", "অনলাইন ব্যবহারকারী"],
    spOnlineHint: ["当前有效登录会话", "Active login sessions", "Sessões de login ativas", "Sessions de connexion actives", "فعال لاگ ان سیشنز", "সক্রিয় লগইন সেশন"],
    spTables: ["数据表", "Tables", "Tabelas", "Tables", "ٹیبلز", "টেবিল"],
    spTablesHint: ["业务表已接入通用 CRUD 页面", "Business tables available in generic CRUD pages", "Tabelas de negócio disponíveis em páginas CRUD genéricas", "Tables métier disponibles dans les pages CRUD génériques", "کاروباری ٹیبلز جنرک CRUD صفحات میں دستیاب", "ব্যবসায়িক টেবিল জেনেরিক CRUD পৃষ্ঠায় উপলব্ধ"],
    spMenus: ["菜单 / 按钮", "Menus / Buttons", "Menus / Botões", "Menus / Boutons", "مینیو / بٹن", "মেনু / বোতাম"],
    spMenusHint: ["sys_menu 记录总数", "Total sys_menu records", "Total de registros sys_menu", "Total des enregistrements sys_menu", "sys_menu ریکارڈ کل", "sys_menu রেকর্ড মোট"],
    spAccessiblePages: ["可访问页面", "Accessible Pages", "Páginas Acessíveis", "Pages accessibles", "قابل رسائی صفحات", "অ্যাক্সেসযোগ্য পৃষ্ঠা"],
    spPagesHint: ["当前用户 getRouters 页面数", "Pages from current user getRouters", "Páginas de getRouters do usuário atual", "Pages getRouters de l'utilisateur actuel", "موجودہ صارف کے getRouters صفحات", "বর্তমান ব্যবহারকারীর getRouters পৃষ্ঠা"],
    spUsers: ["用户数", "Users", "Usuários", "Utilisateurs", "صارفین", "ব্যবহারকারী"],
    spUsersHint: ["sys_user 记录总数", "Total sys_user records", "Total de registros sys_user", "Total des enregistrements sys_user", "sys_user ریکارڈ کل", "sys_user রেকর্ড মোট"],
    spOperLogs: ["操作日志", "Operation Logs", "Logs de Operação", "Journaux d'opérations", "آپریشن لاگز", "অপারেশন লগ"],
    spOperLogsHint: ["sys_oper_log 审计记录", "sys_oper_log audit records", "Registros de auditoria sys_oper_log", "Enregistrements d'audit sys_oper_log", "sys_oper_log آڈٹ ریکارڈ", "sys_oper_log অডিট রেকর্ড"],
    spLoginLogs: ["登录日志", "Login Logs", "Logs de Login", "Journaux de connexion", "لاگ ان لاگز", "লগইন লগ"],
    spLoginLogsHint: ["sys_logininfor 记录总数", "Total sys_logininfor records", "Total de registros sys_logininfor", "Total des enregistrements sys_logininfor", "sys_logininfor ریکارڈ کل", "sys_logininfor রেকর্ড মোট"],
    spQuickLinks: ["常用入口", "Quick Links", "Atalhos", "Accès rapides", "فوری روابط", "দ্রুত লিংক"],
    spQuickLinksHint: ["快速跳转到审计与系统配置", "Jump to audit and system configuration", "Acesso rápido a auditoria e configuração", "Accès rapide à l'audit et à la configuration", "آڈٹ اور سسٹم کنفگ پر جائیں", "অডিট ও সিস্টেম কনফিগে যান"],
    spCacheMonitor: ["缓存监控", "Cache Monitor", "Monitor de Cache", "Surveillance du cache", "کیش مانیٹر", "ক্যাশ মনিটর"],
    spTableMgmt: ["数据表管理", "Table Management", "Gerenciamento de Tabelas", "Gestion des tables", "ٹیبل مینجمنٹ", "টেবিল ব্যবস্থাপনা"],
    spMenuMgmt: ["菜单管理", "Menu Management", "Gerenciamento de Menus", "Gestion des menus", "مینیو مینجمنٹ", "মেনু ব্যবস্থাপনা"]
  };
  if (i18n && i18n.extend) {
    var dict = {};
    LOC.forEach(function (code) { dict[code] = {}; });
    Object.keys(SP_TEXTS).forEach(function (key) {
      LOC.forEach(function (code, idx) { dict[code][key] = SP_TEXTS[key][idx]; });
    });
    i18n.extend(dict);
  }

  function fmtTime(value) {
    if (!value) return "—";
    var text = String(value);
    return text.length > 16 ? text.slice(0, 16).replace("T", " ") : text;
  }

  function pretty(value) {
    if (value === null || value === undefined || value === "") return "—";
    if (typeof value === "string") {
      try { return JSON.stringify(JSON.parse(value), null, 2); } catch (e) { return value; }
    }
    return JSON.stringify(value, null, 2);
  }

  // ==================== AI 工作流可视化查看器（覆盖 /ai/flow） ====================
  async function renderAiFlow(container) {
    var flowsRes = await root.api("GET", "/api/v1/generic/ai_flow?page=1&pageSize=100");
    var flows = (flowsRes.data && flowsRes.data.items) || [];
    var instRes = await root.api("GET", "/api/v1/generic/ai_flow_instance?page=1&pageSize=30").catch(function () { return { data: {} }; });
    var instances = (instRes.data && instRes.data.items) || [];
    var activeTab = "flows";
    var activeId = flows.length ? flows[0].id : null;

    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(st("spAiFlowTitle")) + "</h1><p>" + esc(st("spAiFlowDesc")) + "</p></div>" +
      '<div class="page-actions"><button type="button" class="btn" id="flow-refresh">' + esc(st("spRefresh")) + "</button>" +
      '<button type="button" class="btn" id="flow-table">' + esc(st("spTableView")) + "</button></div></div>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<button type="button" class="btn btn--sm" id="tab-flows">' + esc(st("spFlowDefs", { n: flows.length })) + "</button>" +
      '<button type="button" class="btn btn--sm" id="tab-instances">' + esc(st("spFlowInstances", { n: instances.length })) + "</button>" +
      '</div></div><div class="flow-shell" id="flow-body"></div></section>';

    var body = container.querySelector("#flow-body");

    function flavorTag(value) {
      var text = String(value || "").toUpperCase();
      var cls = /RUN|ACTIVE|SUCCESS|COMPLETE/.test(text) ? "tag--ok" : /FAIL|ERROR|CANCEL/.test(text) ? "tag--danger" : "tag--warn";
      return '<span class="tag ' + cls + '">' + esc(text || "UNKNOWN") + "</span>";
    }

    function renderFlows() {
      if (!flows.length) {
        body.innerHTML = '<div class="empty">' + esc(st("spNoFlowDefs")) + "</div>";
        return;
      }
      var current = flows.filter(function (f) { return String(f.id) === String(activeId); })[0] || flows[0];
      activeId = current.id;
      var listHtml = flows.map(function (f) {
        return '<button type="button" class="ai-session-item' + (String(f.id) === String(activeId) ? " active" : "") + '" data-id="' + esc(f.id) + '">' +
          "<strong>" + esc(f.name || f.flow_name || f.title || st("spFlowN", { id: f.id })) + "</strong>" +
          '<span class="panel-note">' + esc(f.code || f.flow_key || f.id) + " · " + esc(f.status || "—") + "</span></button>";
      }).join("");
      var def = current.definition || current.graph || current.config || current.dsl || current.content || "";
      var nodes = [];
      var edges = [];
      try {
        var parsed = typeof def === "string" ? JSON.parse(def) : def;
        if (parsed && typeof parsed === "object") {
          nodes = parsed.nodes || parsed.steps || [];
          edges = parsed.edges || parsed.links || [];
        }
      } catch (e) {}
      var nodeHtml = nodes.length
        ? '<div class="flow-nodes">' + nodes.map(function (n, i) {
            return '<div class="flow-node"><div class="flow-node-id">' + esc(n.id || n.key || n.name || st("spNodeN", { n: i + 1 })) + '</div>' +
              '<div class="flow-node-type">' + esc(n.type || n.kind || "step") + "</div>" +
              '<div class="panel-note">' + esc(n.name || n.label || "") + "</div></div>";
          }).join("") + "</div>"
        : "";
      var edgeHtml = edges.length
        ? '<div class="panel-note">' + esc(st("spEdges")) + edges.map(function (e) { return esc((e.from || e.source || "") + " → " + (e.to || e.target || "")); }).join(esc(st("spEdgeSep"))) + "</div>"
        : "";
      body.innerHTML =
        '<div class="flow-side">' + listHtml + "</div>" +
        '<div class="flow-detail">' +
        '<div class="panel-head"><h2 class="panel-title">' + esc(current.name || current.flow_name || st("spFlowN", { id: current.id })) + "</h2>" + flavorTag(current.status) + "</div>" +
        (nodeHtml || '<div class="banner banner--info">' + esc(st("spNoNodeStruct")) + "</div>") +
        edgeHtml +
        '<pre class="log-detail-json">' + esc(pretty(def || current)) + "</pre>" +
        "</div>";
      Array.prototype.forEach.call(body.querySelectorAll(".ai-session-item"), function (btn) {
        btn.addEventListener("click", function () {
          activeId = btn.getAttribute("data-id");
          renderFlows();
        });
      });
    }

    function renderInstances() {
      if (!instances.length) {
        body.innerHTML = '<div class="empty">' + esc(st("spNoInstances")) + "</div>";
        return;
      }
      body.innerHTML =
        '<div class="table-wrap flow-instance-table"><table><thead><tr><th>' + esc(st("spInstId")) + "</th><th>" + esc(st("spFlow")) + "</th><th>" + esc(st("spStatus")) + "</th><th>" + esc(st("spStartTime")) + "</th><th>" + esc(st("spEndTime")) + "</th><th>" + esc(st("spInputOutput")) + "</th></tr></thead><tbody>" +
        instances.map(function (it) {
          return "<tr><td class=\"mono\">" + esc(it.id) + "</td><td>" + esc(it.flow_name || it.flow_id || "—") + "</td><td>" + flavorTag(it.status) + "</td>" +
            "<td>" + esc(fmtTime(it.create_time || it.started_at || it.start_time)) + "</td>" +
            "<td>" + esc(fmtTime(it.finish_time || it.ended_at || it.complete_time)) + "</td>" +
            '<td><button type="button" class="btn-link" data-inst="' + esc(it.id) + '">' + esc(i18n.t("detail")) + "</button></td></tr>";
        }).join("") + "</tbody></table></div>";
      Array.prototype.forEach.call(body.querySelectorAll("[data-inst]"), function (btn) {
        btn.addEventListener("click", async function () {
          try {
            var res = await root.api("GET", "/api/v1/generic/ai_flow_instance/" + encodeURIComponent(btn.getAttribute("data-inst")));
            root.openModal({ title: st("spInstanceDetail") + btn.getAttribute("data-inst"), size: "lg", body: '<pre class="log-detail-json">' + esc(pretty(res.data)) + "</pre>", footer: [{ label: i18n.t("close"), onClick: function (h) { h.close(); } }] });
          } catch (error) { root.toast(st("spLoadFailed") + error.message, "error"); }
        });
      });
    }

    function paint() {
      if (activeTab === "flows") renderFlows();
      else renderInstances();
    }
    container.querySelector("#tab-flows").addEventListener("click", function () { activeTab = "flows"; paint(); });
    container.querySelector("#tab-instances").addEventListener("click", function () { activeTab = "instances"; paint(); });
    container.querySelector("#flow-table").addEventListener("click", function () { root.navigate("/system/tables/ai_flow"); });
    container.querySelector("#flow-refresh").addEventListener("click", function () { root.rerender(); });
    paint();
  }

  // ==================== 工作流待办看板（覆盖 /workflow/task） ====================
  async function renderWorkflowBoard(container) {
    var tasks = [];
    var keyword = "";

    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(st("spWfTitle")) + "</h1><p>" + esc(st("spWfDesc")) + "</p></div>" +
      '<div class="page-actions"><button type="button" class="btn" id="wf-refresh">' + esc(st("spRefresh")) + "</button>" +
      '<button type="button" class="btn" id="wf-table">' + esc(st("spTableView")) + "</button></div></div>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="wf-search" placeholder="' + esc(st("spWfSearchPlaceholder")) + '">' +
      '<button type="button" class="btn" id="wf-search-btn">' + esc(i18n.t("search")) + "</button>" +
      '<button type="button" class="btn" id="wf-search-reset">' + esc(i18n.t("reset")) + "</button>" +
      '</div><span class="panel-note" id="wf-total"></span></div>' +
      '<div class="wf-board" id="wf-board"></div></section>';

    var board = container.querySelector("#wf-board");
    var totalEl = container.querySelector("#wf-total");

    async function load() {
      var res = await root.api("GET", "/api/v1/generic/wf_bpmn_task?page=1&pageSize=200");
      tasks = (res.data && res.data.items) || [];
      paint();
    }

    function visible() {
      var kw = keyword.toLowerCase();
      if (!kw) return tasks;
      return tasks.filter(function (t) {
        return [t.task_name, t.assignee_name, t.node_id, t.instance_id, t.comment].some(function (v) {
          return String(v || "").toLowerCase().indexOf(kw) >= 0;
        });
      });
    }

    function statusClass(status) {
      var s = String(status || "").toUpperCase();
      if (s === "COMPLETED") return "tag--ok";
      if (s === "CANCELLED" || s === "REJECTED") return "tag--danger";
      if (s === "PENDING" || s === "CLAIMED") return "tag--warn";
      return "tag--muted";
    }

    function cardHtml(t) {
      var status = String(t.status || "UNKNOWN").toUpperCase();
      var actionable = status === "PENDING" || status === "CLAIMED";
      var actions = "";
      if (status === "PENDING") {
        actions += '<button type="button" class="btn btn--sm" data-wf-act="claim" data-id="' + esc(t.task_id) + '">' + esc(st("spClaim")) + "</button>";
      }
      if (actionable) {
        actions += '<button type="button" class="btn btn--sm btn--primary" data-wf-act="approve" data-id="' + esc(t.task_id) + '">' + esc(st("spApprove")) + "</button>";
        actions += '<button type="button" class="btn btn--sm btn--danger" data-wf-act="reject" data-id="' + esc(t.task_id) + '">' + esc(st("spReject")) + "</button>";
      }
      var nodeNote = st("spWfInstanceNode", { inst: t.instance_id || "—", node: t.node_id || "—" });
      var assigneeNote = st("spWfAssignee", { name: t.assignee_name || st("spWfUnassigned") }) +
        (t.decision ? " · " + st("spWfDecision", { value: t.decision }) : "");
      var timeNote = st("spWfCreated", { time: fmtTime(t.create_time) }) +
        (t.complete_time ? " · " + st("spWfCompleted", { time: fmtTime(t.complete_time) }) : "");
      return (
        '<article class="wf-card" data-task="' + esc(t.task_id) + '">' +
        '<div class="wf-card-head"><strong>' + esc(t.task_name || t.node_id || st("spWfUntitled")) + '</strong>' +
        '<span class="tag ' + statusClass(status) + '">' + esc(status) + "</span></div>" +
        '<div class="panel-note">' + esc(nodeNote) + "</div>" +
        '<div class="panel-note">' + esc(assigneeNote) + "</div>" +
        '<div class="panel-note">' + esc(timeNote) + "</div>" +
        (t.comment ? '<div class="wf-comment">' + esc(t.comment) + "</div>" : "") +
        (actions ? '<div class="wf-actions">' + actions + "</div>" : "") +
        "</article>"
      );
    }

    function paint() {
      var items = visible();
      totalEl.textContent = st("spWfTotal", { shown: items.length, total: tasks.length });
      var laneOrder = ["PENDING", "CLAIMED", "COMPLETED", "CANCELLED"];
      var lanes = {};
      laneOrder.forEach(function (s) { lanes[s] = []; });
      items.forEach(function (t) {
        var s = String(t.status || "OTHER").toUpperCase();
        if (!lanes[s]) lanes[s] = [];
        lanes[s].push(t);
      });
      Object.keys(lanes).forEach(function (status) {
        if (!lanes[status].length && laneOrder.indexOf(status) < 0) delete lanes[status];
      });
      board.innerHTML = Object.keys(lanes).map(function (status) {
        var list = lanes[status];
        return '<div class="wf-lane"><div class="wf-lane-head"><strong>' + esc(status) + '</strong><span class="panel-note">' + list.length + "</span></div>" +
          (list.length ? list.map(cardHtml).join("") : '<div class="search-empty">' + esc(st("spWfEmpty")) + "</div>") + "</div>";
      }).join("");

      Array.prototype.forEach.call(board.querySelectorAll("[data-wf-act]"), function (btn) {
        btn.addEventListener("click", async function () {
          var id = btn.getAttribute("data-id");
          var act = btn.getAttribute("data-wf-act");
          if (act === "claim") {
            btn.disabled = true;
            try {
              await root.api("POST", "/api/v1/workflow/task/claim", { taskId: id });
              root.toast(st("spClaimSuccess"), "success");
              await load();
            } catch (error) {
              root.toast(st("spClaimFailed") + error.message, "error");
              btn.disabled = false;
            }
            return;
          }
          root.openModal({
            title: (act === "approve" ? st("spApproveTask") : st("spRejectTask")) + " #" + id,
            size: "md",
            body: '<label class="field-row"><span class="field-label">' + esc(st("spCommentLabel")) + '</span><textarea class="textarea" id="wf-comment" placeholder="' + esc(st("spCommentPlaceholder")) + '"></textarea></label>',
            footer: [
              { label: i18n.t("cancel"), onClick: function (h) { h.close(); } },
              {
                label: act === "approve" ? st("spConfirmApprove") : st("spConfirmReject"),
                kind: act === "approve" ? "primary" : "danger",
                onClick: async function (h, okBtn) {
                  var comment = String(h.body.querySelector("#wf-comment").value || "").trim();
                  okBtn.disabled = true;
                  try {
                    await root.api("POST", "/api/v1/workflow/task/complete", {
                      taskId: id,
                      decision: act === "approve" ? "APPROVE" : "REJECT",
                      comment: comment,
                    });
                    root.toast(act === "approve" ? st("spTaskApproved") : st("spTaskRejected"), "success");
                    h.close();
                    await load();
                  } catch (error) {
                    okBtn.disabled = false;
                    root.toast(st("spSubmitFailed") + error.message, "error");
                  }
                },
              },
            ],
          });
        });
      });
    }

    var searchInput = container.querySelector("#wf-search");
    var doSearch = function () { keyword = searchInput.value.trim(); paint(); };
    container.querySelector("#wf-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    container.querySelector("#wf-search-reset").addEventListener("click", function () { searchInput.value = ""; keyword = ""; paint(); });
    container.querySelector("#wf-table").addEventListener("click", function () { root.navigate("/system/tables/wf_bpmn_task"); });
    container.querySelector("#wf-refresh").addEventListener("click", function () { load().catch(function (error) { root.toast(st("spRefreshFailed") + error.message, "error"); }); });
    await load();
  }

  // ==================== 报表中心（覆盖 /report/definition） ====================
  async function renderReportCenter(container) {
    var defs = [];
    var exports = [];
    var activeId = null;
    var activeTab = "defs";
    var lastRun = null;

    function b64ToBlob(b64, contentType) {
      var binary = atob(String(b64 || ""));
      var bytes = new Uint8Array(binary.length);
      for (var i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
      return new Blob([bytes], { type: contentType || "application/octet-stream" });
    }

    function saveBlob(blob, name) {
      var url = URL.createObjectURL(blob);
      var a = document.createElement("a");
      a.href = url;
      a.download = name || "report";
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
    }

    async function downloadJobFile(jobId, anchorBtn) {
      if (anchorBtn) anchorBtn.disabled = true;
      try {
        var res = await root.api("GET", "/api/v1/report/runtime/exports/" + encodeURIComponent(jobId) + "/file");
        var data = res.data || {};
        var file = data.file || {};
        var fileName = file.file_name || st("spReportFile");
        saveBlob(b64ToBlob(data.contentBase64 || file.content_base64, file.content_type), file.file_name || ("report-" + jobId));
        root.toast(st("spDownloaded", { name: fileName }), "success");
      } catch (error) {
        root.toast(st("spDownloadFailed") + error.message, "error");
      } finally {
        if (anchorBtn) anchorBtn.disabled = false;
      }
    }

    async function exportRun(runId, fmt, anchorBtn) {
      if (anchorBtn) anchorBtn.disabled = true;
      try {
        var created = await root.api("POST", "/api/v1/report/runtime/runs/" + encodeURIComponent(runId) + "/exports", { format: fmt });
        var jobId = (created.data || {}).jobId;
        if (!jobId) throw new Error(st("spNoJobId"));
        await downloadJobFile(jobId, null);
        await load();
      } catch (error) {
        root.toast(st("spExportFailed") + error.message, "error");
      } finally {
        if (anchorBtn) anchorBtn.disabled = false;
      }
    }

    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(st("spReportTitle")) + "</h1><p>" + esc(st("spReportDesc")) + "</p></div>" +
      '<div class="page-actions"><button type="button" class="btn" id="rpt-refresh">' + esc(st("spRefresh")) + "</button>" +
      '<button type="button" class="btn" id="rpt-table">' + esc(st("spTableView")) + "</button></div></div>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<button type="button" class="btn btn--sm" id="rpt-tab-defs">' + esc(st("spReportDefs")) + "</button>" +
      '<button type="button" class="btn btn--sm" id="rpt-tab-exports">' + esc(st("spExportJobs")) + "</button>" +
      '</div><span class="panel-note" id="rpt-note"></span></div><div class="flow-shell" id="rpt-body"></div></section>';

    var body = container.querySelector("#rpt-body");
    var note = container.querySelector("#rpt-note");

    async function load() {
      var defRes = await root.api("GET", "/api/v1/report/definitions");
      defs = (defRes.data && defRes.data.items) || [];
      var expRes = await root.api("GET", "/api/v1/report/runtime/exports").catch(function () { return { data: { items: [] } }; });
      exports = (expRes.data && expRes.data.items) || [];
      if (!activeId && defs.length) activeId = defs[0].report_id || defs[0].id;
      paint();
    }

    function defStatus(status) {
      var s = String(status || "").toUpperCase();
      var cls = s === "PUBLISHED" ? "tag--ok" : s === "ARCHIVED" ? "tag--muted" : "tag--warn";
      return '<span class="tag ' + cls + '">' + esc(s || "DRAFT") + "</span>";
    }

    function paintDefs() {
      note.textContent = defs.length + " · " + st("spReportDefs");
      if (!defs.length) {
        body.innerHTML = '<div class="empty">' + esc(st("spNoReportDefs")) + "</div>";
        return;
      }
      var current = defs.filter(function (d) { return String(d.report_id || d.id) === String(activeId); })[0] || defs[0];
      activeId = current.report_id || current.id;
      var listHtml = defs.map(function (d) {
        var id = d.report_id || d.id;
        return '<button type="button" class="ai-session-item' + (String(id) === String(activeId) ? " active" : "") + '" data-id="' + esc(id) + '">' +
          "<strong>" + esc(d.name || d.code || st("spReportN", { id: id })) + "</strong>" +
          '<span class="panel-note">' + esc(d.code || "") + " · " + esc(d.kind || "SQL") + " · " + esc(d.status || "DRAFT") + "</span></button>";
      }).join("");
      var sql = current.draft_json || current.sql_text || current.sql || current.dataset_json || "";
      body.innerHTML =
        '<div class="flow-side">' + listHtml + "</div>" +
        '<div class="flow-detail">' +
        '<div class="panel-head"><h2 class="panel-title">' + esc(current.name || current.code || st("spReport")) + "</h2>" +
        '<div class="toolbar-group">' + defStatus(current.status) +
        '<button type="button" class="btn btn--sm btn--primary" id="rpt-run">' + esc(st("spRunReport")) + "</button></div></div>" +
        '<div class="kv-grid"><div><span class="panel-note">' + esc(st("spCode")) + '</span><strong>' + esc(current.code || "—") + "</strong></div>" +
        '<div><span class="panel-note">' + esc(st("spType")) + '</span><strong>' + esc(current.kind || "—") + "</strong></div>" +
        '<div><span class="panel-note">' + esc(st("spVersion")) + '</span><strong>' + esc(current.draft_revision || current.published_version_id || "—") + "</strong></div></div>" +
        (sql ? '<pre class="log-detail-json">' + esc(String(sql)) + "</pre>" : '<div class="empty">' + esc(st("spNoSqlDraft")) + "</div>") +
        '<pre class="log-detail-json">' + esc(pretty(current)) + "</pre>" +
        '<div id="rpt-result"></div></div>';

      Array.prototype.forEach.call(body.querySelectorAll(".ai-session-item"), function (btn) {
        btn.addEventListener("click", function () { activeId = btn.getAttribute("data-id"); paintDefs(); });
      });
      var resultEl = body.querySelector("#rpt-result");
      if (resultEl && lastRun && String(lastRun.reportId) === String(activeId)) {
        var cols = Array.isArray(lastRun.columns) ? lastRun.columns : [];
        var rows = Array.isArray(lastRun.rows) ? lastRun.rows : [];
        var preview = rows.slice(0, 100);
        var tableHtml = '<div class="table-wrap"><table><thead><tr>' + cols.map(function (c) { return "<th>" + esc(c) + "</th>"; }).join("") + "</tr></thead><tbody>" +
          (preview.length ? preview.map(function (row) {
            return "<tr>" + cols.map(function (c) {
              var v = row ? row[c] : "";
              if (v !== null && typeof v === "object") v = JSON.stringify(v);
              return "<td>" + esc(v === null || v === undefined ? "" : String(v)) + "</td>";
            }).join("") + "</tr>";
          }).join("") : '<tr><td colspan="' + Math.max(1, cols.length) + '" class="empty">' + esc(st("spQueryEmpty")) + "</td></tr>") +
          "</tbody></table></div>";
        resultEl.innerHTML =
          '<div class="panel-head"><h2 class="panel-title">' + esc(st("spRunResult", { id: lastRun.runId })) + '</h2>' +
          '<div class="toolbar-group"><span class="tag tag--ok">' + esc(lastRun.state || "SUCCEEDED") + '</span>' +
          '<span class="panel-note">' + esc(st("spRows", { n: rows.length })) + (rows.length > 100 ? esc(st("spPreview100")) : "") + '</span>' +
          '<button type="button" class="btn btn--sm" data-rpt-export="csv">' + esc(st("spExportCsv")) + "</button>" +
          '<button type="button" class="btn btn--sm" data-rpt-export="html">' + esc(st("spExportHtml")) + "</button>" +
          '<button type="button" class="btn btn--sm" data-rpt-export="xlsx">' + esc(st("spExportXlsx")) + "</button></div></div>" +
          (cols.length ? tableHtml : '<div class="empty">' + esc(st("spNoColumns")) + "</div>");
        Array.prototype.forEach.call(resultEl.querySelectorAll("[data-rpt-export]"), function (btn) {
          btn.addEventListener("click", function () { exportRun(lastRun.runId, btn.getAttribute("data-rpt-export"), btn); });
        });
      }
      body.querySelector("#rpt-run").addEventListener("click", function () {
        root.openModal({
          title: st("spRunTitle", { name: current.name || current.code }),
          size: "md",
          body: '<label class="field-row"><span class="field-label">' + esc(st("spRunParams")) + '</span><textarea class="textarea" id="rpt-params" placeholder=\'{"startDate":"2026-01-01"}\'></textarea></label>',
          footer: [
            { label: i18n.t("cancel"), onClick: function (h) { h.close(); } },
            {
              label: st("spSubmitRun"),
              kind: "primary",
              onClick: async function (h, okBtn) {
                var raw = String(h.body.querySelector("#rpt-params").value || "").trim();
                var params = {};
                if (raw) {
                  try { params = JSON.parse(raw); } catch (e) { root.toast(st("spParamsInvalid"), "error"); return; }
                }
                okBtn.disabled = true;
                try {
                  var res = await root.api("POST", "/api/v1/report/runtime/runs", { reportId: activeId, parameters: params });
                  var data = res.data || {};
                  lastRun = data;
                  root.toast(st("spRunDone", { rows: data.rowCount || 0, state: data.state || "SUCCEEDED" }), "success");
                  h.close();
                  await load();
                } catch (error) {
                  okBtn.disabled = false;
                  root.toast(st("spSubmitFailed") + error.message, "error");
                }
              },
            },
          ],
        });
      });
    }

    function paintExports() {
      note.textContent = exports.length + " · " + st("spExportJobs");
      if (!exports.length) {
        body.innerHTML = '<div class="empty">' + esc(st("spNoExports")) + "</div>";
        return;
      }
      body.innerHTML = '<div class="table-wrap flow-instance-table"><table><thead><tr><th>' + esc(st("spJobId")) + "</th><th>" + esc(st("spReport")) + "</th><th>" + esc(st("spStatus")) + "</th><th>" + esc(st("spFormat")) + "</th><th>" + esc(st("spCreatedTime")) + "</th><th>" + esc(st("spFile")) + "</th></tr></thead><tbody>" +
        exports.map(function (e) {
          var jobId = e.job_id || e.id;
          return '<tr><td class="mono">' + esc(jobId) + '</td><td>' + esc(e.run_id || e.report_id || e.report_name || "—") + "</td><td>" +
            '<span class="tag tag--ok">' + esc(e.state || e.status || "—") + "</span></td><td>" + esc(e.format || "—") + "</td><td>" +
            esc(fmtTime(e.create_time)) + '</td><td><button type="button" class="btn-link" data-export="' + esc(jobId) + '">' + esc(i18n.t("detail")) + "</button> " +
            '<button type="button" class="btn-link" data-download="' + esc(jobId) + '">' + esc(st("spDownload")) + "</button></td></tr>";
        }).join("") + "</tbody></table></div>";
      Array.prototype.forEach.call(body.querySelectorAll("[data-export]"), function (btn) {
        btn.addEventListener("click", async function () {
          try {
            var res = await root.api("GET", "/api/v1/report/runtime/exports/" + encodeURIComponent(btn.getAttribute("data-export")));
            root.openModal({ title: st("spExportDetail") + btn.getAttribute("data-export"), size: "lg", body: '<pre class="log-detail-json">' + esc(pretty(res.data)) + "</pre>", footer: [{ label: i18n.t("close"), onClick: function (h) { h.close(); } }] });
          } catch (error) { root.toast(st("spLoadFailed") + error.message, "error"); }
        });
      });
      Array.prototype.forEach.call(body.querySelectorAll("[data-download]"), function (btn) {
        btn.addEventListener("click", function () { downloadJobFile(btn.getAttribute("data-download"), btn); });
      });
    }

    function paint() {
      if (activeTab === "defs") paintDefs();
      else paintExports();
    }

    container.querySelector("#rpt-tab-defs").addEventListener("click", function () { activeTab = "defs"; paint(); });
    container.querySelector("#rpt-tab-exports").addEventListener("click", function () { activeTab = "exports"; paint(); });
    container.querySelector("#rpt-table").addEventListener("click", function () { root.navigate("/system/tables/rpt_definition"); });
    container.querySelector("#rpt-refresh").addEventListener("click", function () { load().catch(function (error) { root.toast(st("spRefreshFailed") + error.message, "error"); }); });
    await load();
  }

  // ==================== SN 追溯时间线（覆盖 /production-execution/sn） ====================
  async function renderSnTrace(container) {
    var sns = [];
    var keyword = "";
    var activeSn = null;
    var snSource = "pro";
    var steps = [];
    var bindLogs = [];
    var allSns = [];

    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(st("spSnTitle")) + "</h1><p>" + esc(st("spSnDesc")) + "</p></div>" +
      '<div class="page-actions"><button type="button" class="btn" id="sn-table">' + esc(st("spTableView")) + "</button></div></div>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="sn-search" placeholder="' + esc(st("spSnPlaceholder")) + '">' +
      '<button type="button" class="btn" id="sn-search-btn">' + esc(st("spTrace")) + "</button>" +
      '<button type="button" class="btn" id="sn-reset">' + esc(i18n.t("reset")) + "</button>" +
      '</div><span class="panel-note" id="sn-note"></span></div>' +
      '<div class="trace-shell" id="sn-body"></div></section>';

    var body = container.querySelector("#sn-body");
    var note = container.querySelector("#sn-note");

    async function load() {
      var q = keyword ? "&keyword=" + encodeURIComponent(keyword) : "";
      var res = await root.api("GET", "/api/v1/generic/pro_sn?page=1&pageSize=200" + q);
      sns = (res.data && res.data.items) || [];
      snSource = "pro";
      if (!sns.length) {
        var wmRes = await root.api("GET", "/api/v1/generic/wm_sn?page=1&pageSize=200" + q).catch(function () { return { data: { items: [] } }; });
        sns = ((wmRes.data && wmRes.data.items) || []).map(function (s) {
          return Object.assign({}, s, { sn_status: s.sn_status || s.status || "IN_STOCK", wo_no: s.wo_no || "—", card_no: s.card_no || "—" });
        });
        snSource = "wm";
      }
      if (sns.length && !activeSn) activeSn = sns[0].sn_code || String(sns[0].sn_id);
      await loadActive();
    }

    async function loadActive() {
      steps = [];
      bindLogs = [];
      var row = sns.filter(function (s) { return String(s.sn_code || s.sn_id) === String(activeSn); })[0];
      if (!row) {
        paint();
        return;
      }
      if (snSource === "wm") {
        steps = [];
        bindLogs = [];
        allSns = [];
        paint();
        return;
      }
      var calls = [
        root.api("GET", "/api/v1/generic/pro_flow_card_step?page=1&pageSize=200&keyword=" + encodeURIComponent(row.card_no || "")).catch(function () { return { data: { items: [] } }; }),
        root.api("GET", "/api/v1/generic/mes_sn_bind_log?page=1&pageSize=200&keyword=" + encodeURIComponent(row.sn_code || "")).catch(function () { return { data: { items: [] } }; }),
        root.api("GET", "/api/v1/generic/pro_sn?page=1&pageSize=200&keyword=" + encodeURIComponent(row.sn_code || "")).catch(function () { return { data: { items: [] } }; }),
      ];
      var results = await Promise.all(calls);
      steps = ((results[0].data && results[0].data.items) || []).filter(function (s) { return !row.card_id || String(s.card_id) === String(row.card_id); });
      bindLogs = ((results[1].data && results[1].data.items) || []).filter(function (b) {
        return String(b.parent_sn_code || b.component_sn_code || "").indexOf(row.sn_code || "") >= 0;
      });
      allSns = (results[2].data && results[2].data.items) || [];
      paint();
    }

    function paint() {
      note.textContent = st("spSnMatches", { n: sns.length });
      if (!sns.length) {
        body.innerHTML = '<div class="empty">' + esc(st("spSnNotFound")) + "</div>";
        return;
      }
      var row = sns.filter(function (s) { return String(s.sn_code || s.sn_id) === String(activeSn); })[0] || sns[0];
      activeSn = row.sn_code || String(row.sn_id);
      var listHtml = sns.slice(0, 80).map(function (s) {
        var key = s.sn_code || String(s.sn_id);
        return '<button type="button" class="ai-session-item' + (String(key) === String(activeSn) ? " active" : "") + '" data-sn="' + esc(key) + '">' +
          "<strong class=\"mono\">" + esc(key) + "</strong>" +
          '<span class="panel-note">' + esc(s.material_name || s.material_code || "—") + " · " + esc(s.sn_status || "—") + " · " + esc(s.wo_no || "—") + "</span></button>";
      }).join("");

      var events = [];
      events.push({
        time: row.create_time,
        title: snSource === "wm" ? st("spWmSnBuild") : st("spSnBuild"),
        desc: snSource === "wm"
          ? st("spWmSnDesc", { state: row.sn_status || "—", wh: row.warehouse_name || row.warehouse_code || "—", loc: row.location_code || "—", doc: row.source_doc_no || "—" })
          : st("spSnDesc", { state: row.sn_status || "—", wo: row.wo_no || "—", card: row.card_no || "—" }),
        tag: "tag--ok",
      });
      if (snSource === "wm" && row.update_time) {
        events.push({
          time: row.update_time,
          title: st("spWmSnUpdated"),
          desc: st("spWmSnUpdatedDesc", { state: row.sn_status || "—", batch: row.batch_code || "—" }),
          tag: "tag--muted",
        });
      }
      steps.forEach(function (s) {
        var processName = s.process_name || s.process_code || ("#" + s.sequence_num);
        events.push({
          time: s.actual_start_time || s.create_time,
          title: st("spStep", { name: processName }),
          desc: st("spStepDesc", { state: s.step_status || "—", op: s.operator_name || "—", good: s.good_qty || 0, defect: s.defect_qty || 0 }),
          tag: s.step_status === "COMPLETED" ? "tag--ok" : "tag--warn",
        });
        if (s.actual_end_time) {
          events.push({
            time: s.actual_end_time,
            title: st("spStepDone", { name: processName }),
            desc: st("spStepDoneDesc", { good: s.good_qty || 0, defect: s.defect_qty || 0 }),
            tag: "tag--ok",
          });
        }
      });
      bindLogs.forEach(function (b) {
        events.push({
          time: b.create_time || b.update_time,
          title: st("spSnBind", { action: b.action || "BIND" }),
          desc: st("spSnBindDesc", { parent: b.parent_sn_code || "—", child: b.component_sn_code || b.new_component_sn_code || "—" }) + (b.reason ? " · " + st("spReason") + ": " + b.reason : ""),
          tag: "tag--muted",
        });
      });
      events = events.filter(function (e) { return e.time; }).sort(function (a, b) { return String(a.time).localeCompare(String(b.time)); });
      var childSn = allSns.filter(function (s) { return String(s.parent_sn_code || "") === String(row.sn_code || ""); });

      body.innerHTML =
        '<div class="flow-side">' + listHtml + "</div>" +
        '<div class="flow-detail">' +
        '<div class="panel-head"><h2 class="panel-title mono">' + esc(row.sn_code || ("SN #" + row.sn_id)) + "</h2>" +
        '<span class="tag ' + (row.sn_status === "SCRAPPED" ? "tag--danger" : "tag--ok") + '">' + esc(row.sn_status || "—") + "</span></div>" +
        '<div class="kv-grid">' +
        "<div><span class=\"panel-note\">" + esc(st("spMaterial")) + "</span><strong>" + esc((row.material_code || "—") + " " + (row.material_name || "")) + "</strong></div>" +
        (snSource === "wm"
          ? "<div><span class=\"panel-note\">" + esc(st("spWarehouseLoc")) + "</span><strong>" + esc((row.warehouse_name || row.warehouse_code || "—") + " / " + (row.location_code || "—")) + "</strong></div>" +
            "<div><span class=\"panel-note\">" + esc(st("spBatch")) + "</span><strong>" + esc(row.batch_code || "—") + "</strong></div>" +
            "<div><span class=\"panel-note\">" + esc(st("spSourceDoc")) + "</span><strong>" + esc((row.source_doc_type || "—") + " " + (row.source_doc_no || "")) + "</strong></div>"
          : "<div><span class=\"panel-note\">" + esc(st("spWoCard")) + "</span><strong>" + esc((row.wo_no || "—") + " / " + (row.card_no || "—")) + "</strong></div>" +
            "<div><span class=\"panel-note\">" + esc(st("spParentSn")) + "</span><strong class=\"mono\">" + esc(row.parent_sn_code || "—") + "</strong></div>" +
            "<div><span class=\"panel-note\">" + esc(st("spChildSn")) + "</span><strong>" + esc(st("spChildCount", { n: childSn.length })) + "</strong></div>" +
            "<div><span class=\"panel-note\">" + esc(st("spCurrentStep")) + "</span><strong>" + esc(row.current_step_seq || "—") + "</strong></div>") +
        "</div>" +
        '<h3 class="panel-title">' + esc(st("spTimeline")) + "</h3>" +
        (events.length ? '<ol class="trace-timeline">' + events.map(function (e) {
          return '<li><span class="trace-dot"></span><div><div class="trace-time">' + esc(fmtTime(e.time)) + ' <span class="tag ' + e.tag + '">' + esc(e.title) + "</span></div>" +
            '<div class="trace-desc">' + esc(e.desc) + "</div></div></li>";
        }).join("") + "</ol>" : '<div class="empty">' + esc(st("spNoTimeline")) + "</div>") +
        (childSn.length ? '<h3 class="panel-title">' + esc(st("spChildSnTitle")) + '</h3><div class="flow-nodes">' + childSn.map(function (c) {
          return '<div class="flow-node"><div class="flow-node-id mono">' + esc(c.sn_code) + '</div><div class="panel-note">' + esc(c.material_name || c.material_code || "") + " · " + esc(c.sn_status || "") + "</div></div>";
        }).join("") + "</div>" : "") +
        "</div>";

      Array.prototype.forEach.call(body.querySelectorAll("[data-sn]"), function (btn) {
        btn.addEventListener("click", function () { activeSn = btn.getAttribute("data-sn"); loadActive(); });
      });
    }

    var input = container.querySelector("#sn-search");
    var doSearch = function () { keyword = input.value.trim(); activeSn = null; load().catch(function (error) { root.toast(st("spQueryFailed") + error.message, "error"); }); };
    container.querySelector("#sn-search-btn").addEventListener("click", doSearch);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    container.querySelector("#sn-reset").addEventListener("click", function () { input.value = ""; keyword = ""; activeSn = null; load(); });
    container.querySelector("#sn-table").addEventListener("click", function () { root.navigate("/system/tables/" + (snSource === "wm" ? "wm_sn" : "pro_sn")); });
    await load();
  }

  root.registerPage("generic/pro_sn", renderSnTrace);
  root.registerPage("production-execution/sn", renderSnTrace);

  root.registerPage("generic/rpt_definition", renderReportCenter);
  root.registerPage("report/center", renderReportCenter);

  root.registerPage("generic/wf_bpmn_task", renderWorkflowBoard);
  root.registerPage("workflow/task", renderWorkflowBoard);

  // ==================== 系统信息总览（覆盖 /system/info） ====================
  async function renderSystemInfo(container) {
    async function totalOf(path) {
      try {
        var res = await root.api("GET", path);
        var data = res.data || {};
        if (typeof data.total === "number") return data.total;
        if (Array.isArray(data)) return data.length;
        if (data.items) return data.items.length;
        return 0;
      } catch (e) { return 0; }
    }

    var cacheRes = await root.api("GET", "/api/v1/monitor/cache").catch(function () { return { data: {} }; });
    var cache = cacheRes.data || {};
    var onlineRes = await root.api("GET", "/api/v1/monitor/online/list").catch(function () { return { data: {} }; });
    var online = onlineRes.data || {};
    var onlineCount = typeof online.total === "number" ? online.total : (online.items || []).length;
    var tablesRes = await root.api("GET", "/api/v1/meta/tables").catch(function () { return { data: [] }; });
    var tables = Array.isArray(tablesRes.data) ? tablesRes.data : [];
    var routersRes = await root.api("GET", "/getRouters").catch(function () { return { data: [] }; });
    var routers = Array.isArray(routersRes.data) ? routersRes.data : [];
    var pages = 0;
    routers.forEach(function (top) { pages += (top.children || []).length; });
    var counts = await Promise.all([
      totalOf("/api/v1/generic/sys_menu?page=1&pageSize=1"),
      totalOf("/api/v1/generic/sys_user?page=1&pageSize=1"),
      totalOf("/api/v1/generic/sys_oper_log?page=1&pageSize=1"),
      totalOf("/api/v1/generic/sys_logininfor?page=1&pageSize=1"),
    ]);

    var info = cache.info || {};
    var facts = [
      { label: st("spBackendService"), value: st("spRunningOk"), hint: "HTTP 200 · PostgreSQL + Redis", tone: "ok" },
      { label: st("spRedisKeys"), value: info.keys || cache.dbSize || 0, hint: st("spRedisHint"), tone: "ok" },
      { label: st("spOnlineUsers"), value: onlineCount, hint: st("spOnlineHint"), tone: onlineCount > 0 ? "ok" : "warn" },
      { label: st("spTables"), value: tables.length, hint: st("spTablesHint"), tone: "ok" },
      { label: st("spMenus"), value: counts[0], hint: st("spMenusHint"), tone: "ok" },
      { label: st("spAccessiblePages"), value: pages, hint: st("spPagesHint"), tone: "ok" },
      { label: st("spUsers"), value: counts[1], hint: st("spUsersHint"), tone: "ok" },
      { label: st("spOperLogs"), value: counts[2], hint: st("spOperLogsHint"), tone: "ok" },
      { label: st("spLoginLogs"), value: counts[3], hint: st("spLoginLogsHint"), tone: "ok" },
    ];
    var now = new Date();
    var timeText = now.getFullYear() + "-" + String(now.getMonth() + 1).padStart(2, "0") + "-" + String(now.getDate()).padStart(2, "0") + " " +
      String(now.getHours()).padStart(2, "0") + ":" + String(now.getMinutes()).padStart(2, "0") + ":" + String(now.getSeconds()).padStart(2, "0");

    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(st("spSysTitle")) + "</h1><p>" + esc(st("spSysDesc", { time: timeText })) + "</p></div>" +
      '<div class="page-actions"><button type="button" class="btn" id="info-refresh">' + esc(st("spRefresh")) + "</button>" +
      '<button type="button" class="btn" id="info-cache">' + esc(st("spCacheMgmt")) + "</button>" +
      '<button type="button" class="btn" id="info-users">' + esc(st("spUserMgmt")) + "</button></div></div>" +
      '<div class="stats">' + facts.map(function (f) {
        return '<div class="stat' + (f.tone === "ok" ? " stat--ok" : "") + '"><div class="stat-label">' + esc(f.label) + '</div><div class="stat-value">' + esc(String(f.value)) + '</div>' +
          '<div class="stat-foot">' + esc(f.hint) + "</div></div>";
      }).join("") + "</div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + esc(st("spQuickLinks")) + '</h2><span class="panel-note">' + esc(st("spQuickLinksHint")) + "</span></div>" +
      '<div class="toolbar"><div class="toolbar-group">' +
      '<button type="button" class="btn btn--sm" data-go="/system/logs">' + esc(st("spOperLogs")) + "</button>" +
      '<button type="button" class="btn btn--sm" data-go="/system/online-users">' + esc(st("spOnlineUsers")) + "</button>" +
      '<button type="button" class="btn btn--sm" data-go="/system/cache">' + esc(st("spCacheMonitor")) + "</button>" +
      '<button type="button" class="btn btn--sm" data-go="/system/tables">' + esc(st("spTableMgmt")) + "</button>" +
      '<button type="button" class="btn btn--sm" data-go="/system/menus">' + esc(st("spMenuMgmt")) + "</button>" +
      "</div></div></section>";

    container.querySelector("#info-refresh").addEventListener("click", function () { root.rerender(); });
    container.querySelector("#info-cache").addEventListener("click", function () { root.navigate("/system/cache"); });
    container.querySelector("#info-users").addEventListener("click", function () { root.navigate("/system/users"); });
    Array.prototype.forEach.call(container.querySelectorAll("[data-go]"), function (btn) {
      btn.addEventListener("click", function () { root.navigate(btn.getAttribute("data-go")); });
    });
  }

  root.registerPage("system/index", renderSystemInfo);
  root.registerPage("system/info", renderSystemInfo);

  root.registerPage("generic/ai_flow", renderAiFlow);
  root.registerPage("ai/flow", renderAiFlow);
})(window.hede_ERP);