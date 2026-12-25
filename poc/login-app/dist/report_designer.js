/* hede_ERP 报表看板拖拽设计器：覆盖 /report/dashboard 与 generic/rpt_dashboard */
(function (root) {
  "use strict";
  var esc = root.escapeHtml;
  var i18n = root.i18n;
  var st = function (key, vars) { return i18n.t(key, vars); };
  var LOC = ["zh", "en", "pt", "fr", "ur", "bn"];
  var RD_TEXTS = {
    rdTitle: ["仪表盘拖拽设计器", "Dashboard Drag-and-Drop Designer", "Designer de Painel Arrastar e Soltar", "Concepteur de tableau de bord par glisser-déposer", "ڈیش بورڈ ڈریگ اینڈ ڈراپ ڈیزائنر", "ড্যাশবোর্ড ড্র্যাগ-অ্যান্ড-ড্রপ ডিজাইনার"],
    rdDesc: ["拖拽组件调整位置与大小，绑定报表后保存、发布并预览渲染结果。", "Drag widgets to arrange and resize them, bind reports, then save, publish and preview the rendered result.", "Arraste componentes para posicionar e redimensionar, vincule relatórios, salve, publique e pré-visualize o resultado.", "Glissez les composants pour les positionner et les redimensionner, liez des rapports, puis enregistrez, publiez et prévisualisez le rendu.", "وجیٹس کو گھسیٹ کر ترتیب اور سائز دیں، رپورٹ منسلک کریں، پھر محفوظ، شائع اور پیش نظارہ کریں۔", "উইজেট টেনে অবস্থান ও আকার ঠিক করুন, রিপোর্ট সংযুক্ত করে সংরক্ষণ, প্রকাশ ও প্রাকদর্শন করুন।"],
    rdRefresh: ["刷新", "Refresh", "Atualizar", "Actualiser", "تازہ کریں", "রিফ্রেশ"],
    rdTableView: ["表格视图", "Table View", "Visão de Tabela", "Vue tableau", "ٹیبل ویو", "টেবিল ভিউ"],
    rdNew: ["新建仪表盘", "New Dashboard", "Novo Painel", "Nouveau tableau de bord", "نیا ڈیش بورڈ", "নতুন ড্যাশবোর্ড"],
    rdSave: ["保存", "Save", "Salvar", "Enregistrer", "محفوظ کریں", "সংরক্ষণ"],
    rdSaved: ["仪表盘已保存", "Dashboard saved", "Painel salvo", "Tableau de bord enregistré", "ڈیش بورڈ محفوظ ہو گیا", "ড্যাশবোর্ড সংরক্ষিত হয়েছে"],
    rdPublish: ["发布", "Publish", "Publicar", "Publier", "شائع کریں", "প্রকাশ করুন"],
    rdPublished: ["仪表盘已发布", "Dashboard published", "Painel publicado", "Tableau de bord publié", "ڈیش بورڈ شائع ہو گیا", "ড্যাশবোর্ড প্রকাশিত হয়েছে"],
    rdPreview: ["预览", "Preview", "Pré-visualizar", "Prévisualiser", "پیش نظارہ", "প্রাকদর্শন"],
    rdPreviewTitle: ["渲染预览", "Rendered Preview", "Pré-visualização Renderizada", "Aperçu du rendu", "رینڈرڈ پیش نظارہ", "রেন্ডার করা প্রাকদর্শন"],
    rdSelectDashboard: ["请选择或新建仪表盘", "Select or create a dashboard", "Selecione ou crie um painel", "Sélectionnez ou créez un tableau de bord", "ڈیش بورڈ منتخب یا بنائیں", "ড্যাশবোর্ড নির্বাচন বা তৈরি করুন"],
    rdNoDashboards: ["暂无仪表盘，点击“新建仪表盘”开始。", "No dashboards yet. Click New Dashboard to start.", "Nenhum painel ainda. Clique em Novo Painel para começar.", "Aucun tableau de bord. Cliquez sur Nouveau tableau de bord pour commencer.", "ابھی کوئی ڈیش بورڈ نہیں۔ نیا ڈیش بورڈ پر کلک کریں۔", "এখনো কোনো ড্যাশবোর্ড নেই। নতুন ড্যাশবোর্ড ক্লিক করুন।"],
    rdNewTitle: ["新建仪表盘", "New Dashboard", "Novo Painel", "Nouveau tableau de bord", "نیا ڈیش بورڈ", "নতুন ড্যাশবোর্ড"],
    rdName: ["名称", "Name", "Nome", "Nom", "نام", "নাম"],
    rdCode: ["编码", "Code", "Código", "Code", "کوڈ", "কোড"],
    rdNamePlaceholder: ["例如：生产运营看板", "e.g. Production Operations Board", "ex.: Painel de Operações de Produção", "ex. : Tableau des opérations de production", "مثلاً: پیداواری آپریشنز بورڈ", "যেমন: উৎপাদন পরিচালনা বোর্ড"],
    rdCodePlaceholder: ["留空自动生成", "Leave blank to auto-generate", "Deixe em branco para gerar automaticamente", "Laisser vide pour générer automatiquement", "خالی چھوڑیں تو خودکار بنے گا", "খালি রাখলে স্বয়ংক্রিয়ভাবে তৈরি হবে"],
    rdNameRequired: ["请填写仪表盘名称", "Please enter a dashboard name", "Informe o nome do painel", "Veuillez saisir un nom de tableau de bord", "براہ کرم ڈیش بورڈ کا نام درج کریں", "অনুগ্রহ করে ড্যাশবোর্ডের নাম লিখুন"],
    rdCreated: ["仪表盘已创建", "Dashboard created", "Painel criado", "Tableau de bord créé", "ڈیش بورڈ بن گیا", "ড্যাশবোর্ড তৈরি হয়েছে"],
    rdLoadFailed: ["加载失败：", "Failed to load: ", "Falha ao carregar: ", "Échec du chargement : ", "لوڈ ناکام: ", "লোড ব্যর্থ: "],
    rdSaveFailed: ["保存失败：", "Save failed: ", "Falha ao salvar: ", "Échec de l'enregistrement : ", "محفوظ کرنے میں ناکامی: ", "সংরক্ষণ ব্যর্থ: "],
    rdPublishFailed: ["发布失败：", "Publish failed: ", "Falha ao publicar: ", "Échec de la publication : ", "شائع کرنے میں ناکامی: ", "প্রকাশ ব্যর্থ: "],
    rdPreviewFailed: ["预览失败：", "Preview failed: ", "Falha na pré-visualização: ", "Échec de l'aperçu : ", "پیش نظارے میں ناکامی: ", "প্রাকদর্শন ব্যর্থ: "],
    rdCreateFailed: ["创建失败：", "Create failed: ", "Falha ao criar: ", "Échec de la création : ", "تخلیق ناکام: ", "তৈরি ব্যর্থ: "],
    rdWidgets: ["组件", "Widgets", "Componentes", "Composants", "وجیٹس", "উইজেট"],
    rdAddWidget: ["添加组件", "Add Widget", "Adicionar Componente", "Ajouter un composant", "وجیٹ شامل کریں", "উইজেট যোগ করুন"],
    rdAddKpi: ["指标卡", "KPI Card", "Cartão KPI", "Carte KPI", "KPI کارڈ", "KPI কার্ড"],
    rdAddChart: ["图表", "Chart", "Gráfico", "Graphique", "چارٹ", "চার্ট"],
    rdAddTable: ["表格", "Table", "Tabela", "Tableau", "ٹیبل", "টেবিল"],
    rdAddText: ["文本", "Text", "Texto", "Texte", "متن", "টেক্সট"],
    rdAddMarkdown: ["Markdown", "Markdown", "Markdown", "Markdown", "Markdown", "Markdown"],
    rdProps: ["属性", "Properties", "Propriedades", "Propriétés", "خصوصیات", "বৈশিষ্ট্য"],
    rdNoWidgetSelected: ["选择画布中的组件以编辑属性。", "Select a widget on the canvas to edit its properties.", "Selecione um componente na tela para editar suas propriedades.", "Sélectionnez un composant sur le canevas pour modifier ses propriétés.", "خصوصیات میں ترمیم کے لیے کینوس کا وجیٹ منتخب کریں۔", "বৈশিষ্ট্য সম্পাদনার জন্য ক্যানভাসের একটি উইজেট নির্বাচন করুন।"],
    rdPropTitle: ["标题", "Title", "Título", "Titre", "عنوان", "শিরোনাম"],
    rdPropType: ["类型", "Type", "Tipo", "Type", "قسم", "ধরন"],
    rdPropReport: ["绑定报表", "Bound Report", "Relatório Vinculado", "Rapport lié", "منسلک رپورٹ", "সংযুক্ত রিপোর্ট"],
    rdNoReport: ["未绑定报表", "No report bound", "Nenhum relatório vinculado", "Aucun rapport lié", "کوئی رپورٹ منسلک نہیں", "কোনো রিপোর্ট সংযুক্ত নয়"],
    rdPropX: ["列位置 X", "Column X", "Coluna X", "Colonne X", "کالم X", "কলাম X"],
    rdPropY: ["行位置 Y", "Row Y", "Linha Y", "Ligne Y", "قطار Y", "সারি Y"],
    rdPropW: ["跨度 W", "Width W", "Largura W", "Largeur W", "چوڑائی W", "প্রস্থ W"],
    rdPropH: ["高度 H", "Height H", "Altura H", "Hauteur H", "اونچائی H", "উচ্চতা H"],
    rdPropContent: ["内容", "Content", "Conteúdo", "Contenu", "مواد", "বিষয়বস্তু"],
    rdPropAgg: ["聚合方式", "Aggregation", "Agregação", "Agrégation", "اجتماع", "সমষ্টি"],
    rdPropValueCol: ["数值列", "Value Column", "Coluna de Valor", "Colonne de valeur", "قدر کالم", "মান কলাম"],
    rdPropChartType: ["图表类型", "Chart Type", "Tipo de Gráfico", "Type de graphique", "چارٹ قسم", "চার্টের ধরন"],
    rdPropXCol: ["分类列 X", "Category X", "Categoria X", "Catégorie X", "زمرہ X", "শ্রেণি X"],
    rdPropYCol: ["数值列 Y", "Value Y", "Valor Y", "Valeur Y", "قدر Y", "মান Y"],
    rdPropColPlaceholder: ["留空自动选择", "Blank = auto select", "Vazio = seleção automática", "Vide = sélection auto", "خالی = خودکار انتخاب", "খালি = স্বয়ংক্রিয় নির্বাচন"],
    rdDelete: ["删除组件", "Delete Widget", "Excluir Componente", "Supprimer le composant", "وجیٹ حذف کریں", "উইজেট মুছুন"],
    rdDuplicate: ["复制组件", "Duplicate Widget", "Duplicar Componente", "Dupliquer le composant", "وجیٹ کاپی کریں", "উইজেট অনুলিপি"],
    rdStatusDraft: ["草稿", "DRAFT", "RASCUNHO", "BROUILLON", "ڈرافٹ", "খসড়া"],
    rdStatusPublished: ["已发布", "PUBLISHED", "PUBLICADO", "PUBLIÉ", "شائع شدہ", "প্রকাশিত"],
    rdStatusArchived: ["已归档", "ARCHIVED", "ARQUIVADO", "ARCHIVÉ", "محفوظ شدہ", "সংরক্ষিত"],
    rdWidgetCount: ["{n} 个组件", "{n} widgets", "{n} componentes", "{n} composants", "{n} وجیٹس", "{n}টি উইজেট"],
    rdOverlap: ["组件位置重叠，已还原", "Widget overlap detected; position restored", "Sobreposição detectada; posição restaurada", "Chevauchement détecté ; position restaurée", "وجیٹ اوورلیپ؛ پوزیشن بحال کر دی گئی", "উইজেট ওভারল্যাপ; অবস্থান পুনরুদ্ধার হয়েছে"],
    rdMoved: ["已移动组件", "Widget moved", "Componente movido", "Composant déplacé", "وجیٹ منتقل ہو گیا", "উইজেট সরানো হয়েছে"],
    rdResized: ["已调整组件大小", "Widget resized", "Componente redimensionado", "Composant redimensionné", "وجیٹ کا سائز تبدیل", "উইজেটের আকার পরিবর্তন হয়েছে"],
    rdDropHint: ["拖动组件标题栏移动，拖动右下角手柄缩放；位置自动吸附网格。", "Drag the widget header to move and the bottom-right handle to resize; snapping to grid.", "Arraste o cabeçalho para mover e a alça inferior direita para redimensionar; encaixe na grade.", "Glissez l'en-tête pour déplacer et la poignée en bas à droite pour redimensionner ; alignement sur la grille.", "وجیٹ ہیڈر سے منتقلی اور نیچے دائیں ہینڈل سے سائز بدلیں؛ گرڈ پر اسنیک ہوگا۔", "উইজেট হেডার টেনে সরান ও নিচ-ডান হাতল টেনে আকার বদলান; গ্রিডে স্ন্যাপ হবে।"],
    rdTypeKpi: ["指标卡", "KPI", "KPI", "KPI", "KPI", "KPI"],
    rdTypeChart: ["图表", "Chart", "Gráfico", "Graphique", "چارٹ", "চার্ট"],
    rdTypeTable: ["表格", "Table", "Tabela", "Tableau", "ٹیبل", "টেবিল"],
    rdTypeText: ["文本", "Text", "Texto", "Texte", "متن", "টেক্সট"],
    rdTypeMarkdown: ["Markdown", "Markdown", "Markdown", "Markdown", "Markdown", "Markdown"],
    rdAggSum: ["求和", "Sum", "Soma", "Somme", "رقم", "যোগফল"],
    rdAggAvg: ["平均", "Average", "Média", "Moyenne", "اوسط", "গড়"],
    rdAggCount: ["计数", "Count", "Contagem", "Nombre", "گنتی", "গণনা"],
    rdAggMax: ["最大值", "Max", "Máx.", "Max", "زیادہ سے زیادہ", "সর্বোচ্চ"],
    rdAggMin: ["最小值", "Min", "Mín.", "Min", "کم از کم", "সর্বনিম্ন"],
    rdChartBar: ["柱状图", "Bar", "Barras", "Barres", "بار", "বার"],
    rdChartLine: ["折线图", "Line", "Linhas", "Ligne", "لائن", "লাইন"],
    rdChartPie: ["饼图", "Pie", "Pizza", "Camembert", "پائی", "পাই"],
    rdNoData: ["暂无渲染数据", "No rendered data", "Sem dados renderizados", "Aucune donnée rendue", "کوئی رینڈرڈ ڈیٹا نہیں", "রেন্ডার করা ডেটা নেই"],
    rdReportMissing: ["组件未绑定报表", "Widget has no bound report", "Componente sem relatório vinculado", "Composant sans rapport lié", "وجیٹ سے کوئی رپورٹ منسلک نہیں", "উইজেটে কোনো রিপোর্ট সংযুক্ত নেই"],
    rdGrid: ["网格列数 / 行高", "Grid columns / row height", "Colunas / altura da grade", "Colonnes / hauteur de grille", "گرڈ کالم / قطار اونچائی", "গ্রিড কলাম / সারির উচ্চতা"],
    rdConfirmDelete: ["确认删除所选组件？", "Delete the selected widget?", "Excluir o componente selecionado?", "Supprimer le composant sélectionné ?", "منتخب وجیٹ حذف کریں؟", "নির্বাচিত উইজেট মুছবেন?"],
    rdConfirm: ["确认删除", "Delete", "Excluir", "Supprimer", "حذف کریں", "মুছুন"],
    rdCancel: ["取消", "Cancel", "Cancelar", "Annuler", "منسوخ", "বাতিল"],
    rdRenderRows: ["显示前 {shown} / {total} 行", "Showing {shown} / {total} rows", "Mostrando {shown} / {total} linhas", "Affichage de {shown} / {total} lignes", "{shown} / {total} قطاریں دکھائی گئیں", "{shown} / {total}টি সারি দেখানো হচ্ছে"],
    rdUnsavedHint: ["有未保存的更改", "Unsaved changes", "Alterações não salvas", "Modifications non enregistrées", "غیر محفوظ تبدیلیاں", "অসংরক্ষিত পরিবর্তন"],
    rdSaveFirst: ["请先保存仪表盘", "Please save the dashboard first", "Salve o painel primeiro", "Veuillez d'abord enregistrer le tableau de bord", "پہلے ڈیش بورڈ محفوظ کریں", "আগে ড্যাশবোর্ড সংরক্ষণ করুন"],
    rdPublishNoWidgets: ["发布前至少需要一个组件", "At least one widget is required before publishing", "É necessário pelo menos um componente antes de publicar", "Au moins un composant est requis avant publication", "شائع کرنے سے پہلے کم از کم ایک وجیٹ ضروری ہے", "প্রকাশের আগে অন্তত একটি উইজেট প্রয়োজন"],
    rdNoWidgetsPreview: ["暂无可预览的组件", "No widgets to preview", "Nenhum componente para pré-visualizar", "Aucun composant à prévisualiser", "پیش نظارے کے لیے کوئی وجیٹ نہیں", "প্রাকদর্শনের জন্য কোনো উইজেট নেই"],
    rdDashboards: ["仪表盘", "Dashboards", "Painéis", "Tableaux de bord", "ڈیش بورڈز", "ড্যাশবোর্ড"]
  };
  (function () {
    var dict = {};
    LOC.forEach(function (code) { dict[code] = {}; });
    Object.keys(RD_TEXTS).forEach(function (key) {
      LOC.forEach(function (code, idx) { dict[code][key] = RD_TEXTS[key][idx]; });
    });
    i18n.extend(dict);
  })();

  var TYPES = ["kpi", "chart", "table", "text", "markdown"];

  function clone(obj) { try { return JSON.parse(JSON.stringify(obj)); } catch (e) { return obj; } }
  function num(v, fallback) { var n = Number(v); return isFinite(n) ? n : fallback; }
  function clamp(v, lo, hi) { return Math.max(lo, Math.min(hi, v)); }
  function typeLabel(type) {
    return st("rdType" + String(type || "table").charAt(0).toUpperCase() + String(type || "table").slice(1));
  }
  function statusLabel(status) {
    var s = String(status || "DRAFT").toUpperCase();
    if (s === "PUBLISHED") return st("rdStatusPublished");
    if (s === "ARCHIVED") return st("rdStatusArchived");
    return st("rdStatusDraft");
  }
  function blankWidget(type, index) {
    var defaults = { kpi: [3, 2], chart: [6, 4], table: [6, 4], text: [6, 3], markdown: [6, 3] }[type] || [6, 4];
    var config = {};
    if (type === "text" || type === "markdown") config = { content: "" };
    if (type === "kpi") config = { agg: "sum" };
    if (type === "chart") config = { chartType: "bar" };
    return { id: "w" + Date.now().toString(36) + Math.floor(Math.random() * 1000), type: type, title: typeLabel(type) + " " + (index + 1), x: 0, y: 0, w: defaults[0], h: defaults[1], reportId: null, config: config };
  }

  async function renderDesigner(container) {
    var dashboards = [];
    var definitions = [];
    var current = null;
    var layout = { cols: 12, rowHeight: 80, gap: 12, type: "grid" };
    var widgets = [];
    var activeWidgetId = null;
    var dirty = false;
    var lastPreview = null;
    var dragMoved = false;

    container.innerHTML =
      '<div class="page-head"><div><h1>' + esc(st("rdTitle")) + "</h1><p>" + esc(st("rdDesc")) + "</p></div>" +
      '<div class="page-actions"><button type="button" class="btn" id="rd-refresh">' + esc(st("rdRefresh")) + "</button>" +
      '<button type="button" class="btn" id="rd-table">' + esc(st("rdTableView")) + "</button></div></div>" +
      '<div class="rd-shell">' +
      '<aside class="panel rd-side"><div class="panel-head"><h2 class="panel-title">' + esc(st("rdDashboards")) + '</h2>' +
      '<button type="button" class="btn btn--sm btn--primary" id="rd-new">' + esc(st("rdNew")) + "</button></div>" +
      '<div id="rd-list" class="rd-list"></div></aside>' +
      '<section class="panel rd-main"><div class="rd-toolbar">' +
      '<div class="rd-meta"><input class="input" id="rd-name" placeholder="' + esc(st("rdName")) + '" />' +
      '<input class="input rd-code" id="rd-code" placeholder="' + esc(st("rdCode")) + '" />' +
      '<span class="tag tag--muted" id="rd-status"></span><span class="panel-note" id="rd-count"></span></div>' +
      '<div class="toolbar-group">' +
      '<select class="input rd-add-type" id="rd-add-type" aria-label="' + esc(st("rdAddWidget")) + '">' +
      TYPES.map(function (t) { return '<option value="' + t + '">' + esc(st("rdAddWidget")) + " · " + esc(typeLabel(t)) + "</option>"; }).join("") +
      '</select><button type="button" class="btn btn--sm" id="rd-add">' + esc(st("rdAddWidget")) + "</button>" +
      '<button type="button" class="btn btn--sm" id="rd-save">' + esc(st("rdSave")) + "</button>" +
      '<button type="button" class="btn btn--sm btn--primary" id="rd-publish">' + esc(st("rdPublish")) + "</button>" +
      '<button type="button" class="btn btn--sm" id="rd-preview-btn">' + esc(st("rdPreview")) + "</button>" +
      "</div></div>" +
      '<div class="rd-canvas-wrap"><div class="rd-canvas" id="rd-canvas"></div></div>' +
      '<div class="rd-preview" id="rd-preview-panel"></div></section>' +
      '<aside class="panel rd-props"><div class="panel-head"><h2 class="panel-title">' + esc(st("rdProps")) + "</h2>" +
      '<button type="button" class="btn btn--sm" id="rd-delete">' + esc(st("rdDelete")) + "</button></div>" +
      '<div id="rd-props-body" class="rd-props-body"></div></aside></div>';

    var listEl = container.querySelector("#rd-list");
    var canvas = container.querySelector("#rd-canvas");
    var propsBody = container.querySelector("#rd-props-body");
    var nameInput = container.querySelector("#rd-name");
    var codeInput = container.querySelector("#rd-code");
    var statusEl = container.querySelector("#rd-status");
    var countEl = container.querySelector("#rd-count");
    var previewEl = container.querySelector("#rd-preview-panel");
    var deleteBtn = container.querySelector("#rd-delete");

    function markDirty() {
      dirty = true;
      countEl.textContent = st("rdWidgetCount", { n: widgets.length }) + (dirty ? " · " + st("rdUnsavedHint") : "");
    }

    function currentWidget() {
      return widgets.filter(function (w) { return w.id === activeWidgetId; })[0] || null;
    }

    function gridGeom() {
      var cols = Math.max(1, num(layout.cols, 12));
      var rowH = Math.max(20, num(layout.rowHeight, 80));
      var gap = Math.max(0, num(layout.gap, 12));
      var width = canvas.clientWidth || 900;
      var cellW = Math.max(20, (width - gap * (cols - 1)) / cols);
      return { cols: cols, rowH: rowH, gap: gap, cellW: cellW };
    }

    function overlaps(w, others) {
      return others.some(function (o) {
        if (o.id === w.id) return false;
        return w.x < o.x + o.w && o.x < w.x + w.w && w.y < o.y + o.h && o.y < w.y + w.h;
      });
    }

    function placeEl(el, w) {
      var g = gridGeom();
      el.style.left = (w.x * (g.cellW + g.gap)) + "px";
      el.style.top = (w.y * (g.rowH + g.gap)) + "px";
      el.style.width = (w.w * g.cellW + (w.w - 1) * g.gap) + "px";
      el.style.height = (w.h * g.rowH + (w.h - 1) * g.gap) + "px";
    }

    function widgetInnerHtml(w) {
      if (w.type === "text" || w.type === "markdown") {
        var text = (w.config && w.config.content) || "";
        return '<div class="rd-widget-text">' + esc(text || "…") + "</div>";
      }
      var def = definitions.filter(function (d) { return String(d.report_id || d.id) === String(w.reportId); })[0];
      var bound = w.reportId && def ? (def.name || def.code || ("#" + w.reportId)) : st("rdReportMissing");
      if (w.type === "kpi") {
        return '<div class="rd-widget-placeholder"><strong>KPI</strong><span>' + esc(bound) + '</span><span class="panel-note">' + esc(w.config && w.config.agg || "sum") + "</span></div>";
      }
      if (w.type === "chart") {
        return '<div class="rd-widget-placeholder"><strong>' + esc((w.config && w.config.chartType) || "bar") + '</strong><span>' + esc(bound) + "</span></div>";
      }
      return '<div class="rd-widget-placeholder"><strong>' + esc(st("rdTypeTable")) + '</strong><span>' + esc(bound) + "</span></div>";
    }

    function paintList() {
      if (!dashboards.length) {
        listEl.innerHTML = '<div class="empty">' + esc(st("rdNoDashboards")) + "</div>";
        return;
      }
      listEl.innerHTML = dashboards.map(function (d) {
        var id = d.dashboard_id || d.dashboardId;
        return '<button type="button" class="ai-session-item' + (current && String(current.dashboard_id || current.dashboardId) === String(id) ? " active" : "") + '" data-rd-id="' + esc(id) + '">' +
          "<strong>" + esc(d.name || d.code || ("#" + id)) + "</strong>" +
          '<span class="panel-note">' + esc(d.code || "") + " · " + esc(statusLabel(d.status)) + "</span></button>";
      }).join("");
      Array.prototype.forEach.call(listEl.querySelectorAll("[data-rd-id]"), function (btn) {
        btn.addEventListener("click", function () {
          if (dirty && !window.confirm(st("rdUnsavedHint"))) return;
          selectDashboard(btn.getAttribute("data-rd-id"));
        });
      });
    }

    function paintCanvas() {
      if (!current) {
        canvas.innerHTML = '<div class="empty">' + esc(st("rdSelectDashboard")) + "</div>";
        return;
      }
      canvas.innerHTML = widgets.map(function (w) {
        return '<div class="rd-widget' + (w.id === activeWidgetId ? " is-selected" : "") + '" data-rd-widget="' + esc(w.id) + '">' +
          '<div class="rd-widget-head"><span class="rd-widget-title">' + esc(w.title || typeLabel(w.type)) + "</span>" +
          '<span class="rd-widget-type">' + esc(typeLabel(w.type)) + '</span></div>' +
          '<div class="rd-widget-body">' + widgetInnerHtml(w) + "</div>" +
          '<span class="rd-widget-resize" title="' + esc(st("rdDropHint")) + '"></span></div>';
      }).join("") + '<div class="rd-canvas-hint">' + esc(st("rdDropHint")) + "</div>";
      Array.prototype.forEach.call(canvas.querySelectorAll("[data-rd-widget]"), function (el) {
        var w = widgets.filter(function (x) { return x.id === el.getAttribute("data-rd-widget"); })[0];
        if (!w) return;
        placeEl(el, w);
        el.addEventListener("pointerdown", function (ev) {
          if (ev.target.closest(".rd-widget-resize")) return;
          activeWidgetId = w.id;
          window.requestAnimationFrame(function () { paintCanvas(); paintProps(); });
        });
        var head = el.querySelector(".rd-widget-head");
        var handle = el.querySelector(".rd-widget-resize");
        head.addEventListener("pointerdown", function (ev) { startDrag(ev, w, "move", el); });
        handle.addEventListener("pointerdown", function (ev) { startDrag(ev, w, "resize", el); });
      });
      if (widgets.length) {
        var g = gridGeom();
        var maxRow = widgets.reduce(function (m, w) { return Math.max(m, w.y + w.h); }, 0);
        canvas.style.minHeight = Math.max(360, maxRow * (g.rowH + g.gap) + g.gap + 28) + "px";
      }
    }

    function startDrag(ev, w, mode, el) {
      if (ev.button !== undefined && ev.button !== 0) return;
      if (ev.target && ev.target.closest && ev.target.closest("button")) return;
      ev.preventDefault();
      ev.stopPropagation();
      activeWidgetId = w.id;
      var g = gridGeom();
      var others = widgets.filter(function (x) { return x.id !== w.id; });
      var orig = { x: w.x, y: w.y, w: w.w, h: w.h };
      var startX = ev.clientX, startY = ev.clientY;
      var moved = false;
      function move(e2) {
        var dx = e2.clientX - startX, dy = e2.clientY - startY;
        if (!moved && Math.abs(dx) < 3 && Math.abs(dy) < 3) return;
        moved = true;
        var next = { id: w.id, x: orig.x, y: orig.y, w: orig.w, h: orig.h };
        if (mode === "move") {
          next.x = clamp(Math.round((orig.x * (g.cellW + g.gap) + dx) / (g.cellW + g.gap)), 0, g.cols - orig.w);
          next.y = Math.max(0, Math.round((orig.y * (g.rowH + g.gap) + dy) / (g.rowH + g.gap)));
        } else {
          next.w = clamp(Math.round((orig.w * g.cellW + (orig.w - 1) * g.gap + dx + g.gap) / (g.cellW + g.gap)), 1, g.cols - orig.x);
          next.h = Math.max(1, Math.round((orig.h * g.rowH + (orig.h - 1) * g.gap + dy + g.gap) / (g.rowH + g.gap)));
        }
        if (overlaps(next, others)) return;
        w.x = next.x; w.y = next.y; w.w = next.w; w.h = next.h;
        placeEl(el, w);
        syncBoxInputs();
      }
      function up() {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        if (overlaps(w, others)) {
          w.x = orig.x; w.y = orig.y; w.w = orig.w; w.h = orig.h;
          root.toast(st("rdOverlap"), "error");
        } else if (moved) {
          markDirty();
          root.toast(mode === "move" ? st("rdMoved") : st("rdResized"), "success");
        }
        paintCanvas();
        paintProps();
      }
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
    }

    function syncBoxInputs() {
      var w = currentWidget();
      if (!w) return;
      ["x", "y", "w", "h"].forEach(function (k) {
        var input = propsBody.querySelector('[data-rd-box="' + k + '"]');
        if (input) input.value = w[k];
      });
    }

    function fieldRow(label, control, hint) {
      return '<label class="field-row rd-field"><span class="field-label">' + esc(label) + "</span>" + control +
        (hint ? '<span class="panel-note">' + esc(hint) + "</span>" : "") + "</label>";
    }

    function selectControl(id, options, value, placeholder) {
      var html = options.map(function (o) {
        return '<option value="' + esc(o.value) + '"' + (String(o.value) === String(value == null ? "" : value) ? " selected" : "") + ">" + esc(o.label) + "</option>";
      }).join("");
      if (placeholder) html = '<option value="">' + esc(placeholder) + "</option>" + html;
      return '<select class="input" id="' + id + '">' + html + "</select>";
    }

    function paintProps() {
      var w = currentWidget();
      deleteBtn.disabled = !w;
      if (!w) {
        propsBody.innerHTML = '<div class="empty">' + esc(st("rdNoWidgetSelected")) + "</div>";
        return;
      }
      var reportOptions = definitions.map(function (d) {
        return { value: d.report_id || d.id, label: (d.name || d.code || ("#" + (d.report_id || d.id))) + " (" + (d.code || d.kind || "") + ")" };
      });
      var cfg = w.config || (w.config = {});
      var html = "";
      html += fieldRow(st("rdPropTitle"), '<input class="input" id="rd-prop-title" value="' + esc(w.title || "") + '" />');
      html += fieldRow(st("rdPropType"), selectControl("rd-prop-type", TYPES.map(function (t) { return { value: t, label: typeLabel(t) }; }), w.type));
      if (["kpi", "chart", "table"].indexOf(w.type) >= 0) {
        html += fieldRow(st("rdPropReport"), selectControl("rd-prop-report", reportOptions, w.reportId || "", st("rdNoReport")));
      }
      html += '<div class="rd-grid-inputs">' +
        fieldRow(st("rdPropX"), '<input class="input" type="number" min="0" data-rd-box="x" value="' + w.x + '" />') +
        fieldRow(st("rdPropY"), '<input class="input" type="number" min="0" data-rd-box="y" value="' + w.y + '" />') +
        fieldRow(st("rdPropW"), '<input class="input" type="number" min="1" data-rd-box="w" value="' + w.w + '" />') +
        fieldRow(st("rdPropH"), '<input class="input" type="number" min="1" data-rd-box="h" value="' + w.h + '" />') +
        "</div>";
      if (w.type === "text" || w.type === "markdown") {
        html += fieldRow(st("rdPropContent"), '<textarea class="textarea" id="rd-prop-content" rows="8">' + esc(cfg.content || "") + "</textarea>");
      } else if (w.type === "kpi") {
        html += fieldRow(st("rdPropAgg"), selectControl("rd-prop-agg", [
          { value: "sum", label: st("rdAggSum") }, { value: "avg", label: st("rdAggAvg") },
          { value: "count", label: st("rdAggCount") }, { value: "max", label: st("rdAggMax") }, { value: "min", label: st("rdAggMin") }
        ], cfg.agg || "sum"));
        html += fieldRow(st("rdPropValueCol"), '<input class="input" id="rd-prop-vcol" value="' + esc(cfg.valueColumn || "") + '" placeholder="' + esc(st("rdPropColPlaceholder")) + '" />');
      } else if (w.type === "chart") {
        html += fieldRow(st("rdPropChartType"), selectControl("rd-prop-chart", [
          { value: "bar", label: st("rdChartBar") }, { value: "line", label: st("rdChartLine") }, { value: "pie", label: st("rdChartPie") }
        ], cfg.chartType || "bar"));
        html += fieldRow(st("rdPropXCol"), '<input class="input" id="rd-prop-xcol" value="' + esc(cfg.x || "") + '" placeholder="' + esc(st("rdPropColPlaceholder")) + '" />');
        html += fieldRow(st("rdPropYCol"), '<input class="input" id="rd-prop-ycol" value="' + esc(cfg.y || "") + '" placeholder="' + esc(st("rdPropColPlaceholder")) + '" />');
      }
      html += '<button type="button" class="btn btn--sm rd-duplicate" id="rd-prop-duplicate">' + esc(st("rdDuplicate")) + "</button>";
      propsBody.innerHTML = html;

      var bind = function (id, event, fn) {
        var el = propsBody.querySelector("#" + id);
        if (el) el.addEventListener(event, fn);
      };
      bind("rd-prop-title", "input", function (e) { w.title = e.target.value; markDirty(); paintCanvas(); });
      bind("rd-prop-type", "change", function (e) {
        w.type = e.target.value;
        if (w.type === "text" || w.type === "markdown") { if (!w.config) w.config = {}; if (typeof w.config.content !== "string") w.config.content = ""; }
        if (w.type === "chart" && !w.config.chartType) w.config.chartType = "bar";
        if (w.type === "kpi" && !w.config.agg) w.config.agg = "sum";
        markDirty(); paintCanvas(); paintProps();
      });
      bind("rd-prop-report", "change", function (e) { w.reportId = e.target.value ? Number(e.target.value) : null; markDirty(); paintCanvas(); });
      Array.prototype.forEach.call(propsBody.querySelectorAll("[data-rd-box]"), function (input) {
        input.addEventListener("change", function () {
          var key = input.getAttribute("data-rd-box");
          var val = Math.floor(Number(input.value));
          if (!isFinite(val)) val = w[key];
          if (key === "x" || key === "y") val = clamp(val, 0, key === "x" ? gridGeom().cols - w.w : 1000);
          else if (key === "w") val = clamp(val, 1, gridGeom().cols - w.x);
          else if (key === "h") val = clamp(val, 1, 1000);
          var next = { id: w.id, x: w.x, y: w.y, w: w.w, h: w.h };
          next[key] = val;
          var others = widgets.filter(function (x) { return x.id !== w.id; });
          if (overlaps(next, others)) {
            root.toast(st("rdOverlap"), "error");
            input.value = w[key];
            return;
          }
          w[key] = val;
          markDirty(); paintCanvas(); paintProps();
        });
      });
      bind("rd-prop-content", "input", function (e) { w.config.content = e.target.value; markDirty(); paintCanvas(); });
      bind("rd-prop-agg", "change", function (e) { w.config.agg = e.target.value; markDirty(); paintCanvas(); });
      bind("rd-prop-vcol", "input", function (e) { w.config.valueColumn = e.target.value; markDirty(); });
      bind("rd-prop-chart", "change", function (e) { w.config.chartType = e.target.value; markDirty(); paintCanvas(); });
      bind("rd-prop-xcol", "input", function (e) { w.config.x = e.target.value; markDirty(); });
      bind("rd-prop-ycol", "input", function (e) { w.config.y = e.target.value; markDirty(); });
      bind("rd-prop-duplicate", "click", function () {
        var copy = clone(w);
        copy.id = "w" + Date.now().toString(36) + Math.floor(Math.random() * 1000);
        copy.title = (w.title || typeLabel(w.type)) + " (2)";
        var others = widgets.slice();
        var placed = false;
        for (var yy = 0; yy < 200 && !placed; yy++) {
          for (var xx = 0; xx <= gridGeom().cols - copy.w && !placed; xx++) {
            var candidate = { id: copy.id, x: xx, y: yy, w: copy.w, h: copy.h };
            if (!overlaps(candidate, others)) { copy.x = xx; copy.y = yy; placed = true; }
          }
        }
        widgets.push(copy); activeWidgetId = copy.id; markDirty(); paintCanvas(); paintProps();
      });
    }

    function selectDashboard(id) {
      var row = dashboards.filter(function (d) { return String(d.dashboard_id || d.dashboardId) === String(id); })[0] || null;
      current = row ? clone(row) : null;
      if (!current) {
        widgets = []; activeWidgetId = null; dirty = false; lastPreview = null;
        nameInput.value = ""; codeInput.value = ""; nameInput.disabled = true; codeInput.disabled = true;
        statusEl.textContent = ""; countEl.textContent = "";
        previewEl.innerHTML = ""; paintList(); paintCanvas(); paintProps();
        return;
      }
      var def = current.definition || current.definitionJson || current.definition_json || {};
      if (typeof def === "string") { try { def = JSON.parse(def); } catch (e) { def = {}; } }
      var lay = def.layout || {};
      layout = { type: "grid", cols: clamp(num(lay.cols, 12), 1, 48), rowHeight: clamp(num(lay.rowHeight != null ? lay.rowHeight : lay.row_height, 80), 20, 1000), gap: clamp(num(lay.gap, 12), 0, 200) };
      widgets = clone(def.widgets || []).map(function (w) {
        w.id = String(w.id || ("w" + Math.random().toString(36).slice(2, 8)));
        w.type = String(w.type || "table").toLowerCase();
        w.title = w.title || "";
        w.x = num(w.x, 0); w.y = num(w.y, 0); w.w = Math.max(1, num(w.w, 6)); w.h = Math.max(1, num(w.h, 4));
        if (w.reportId == null && w.report_id != null) w.reportId = Number(w.report_id);
        if (w.reportId != null) w.reportId = Number(w.reportId) || null;
        w.config = w.config && typeof w.config === "object" ? clone(w.config) : {};
        return w;
      });
      activeWidgetId = null; dirty = false; lastPreview = null;
      nameInput.disabled = false; codeInput.disabled = false;
      nameInput.value = current.name || "";
      codeInput.value = current.code || "";
      statusEl.textContent = statusLabel(current.status);
      statusEl.className = "tag " + (String(current.status).toUpperCase() === "PUBLISHED" ? "tag--ok" : String(current.status).toUpperCase() === "ARCHIVED" ? "tag--muted" : "tag--warn");
      countEl.textContent = st("rdWidgetCount", { n: widgets.length });
      previewEl.innerHTML = "";
      paintList(); paintCanvas(); paintProps();
    }

    function cleanWidgets() {
      return widgets.map(function (w) {
        var out = { id: String(w.id), type: w.type, title: w.title || "", x: num(w.x, 0), y: num(w.y, 0), w: Math.max(1, num(w.w, 1)), h: Math.max(1, num(w.h, 1)), reportId: w.reportId != null ? Number(w.reportId) : null, config: clone(w.config || {}) };
        return out;
      });
    }

    function payload() {
      return {
        name: String(nameInput.value || "").trim(),
        code: String(codeInput.value || "").trim(),
        layout: { type: "grid", cols: layout.cols, rowHeight: layout.rowHeight, gap: layout.gap },
        widgets: cleanWidgets()
      };
    }

    async function save(silent) {
      if (!current) throw new Error(st("rdSelectDashboard"));
      var body = payload();
      if (!body.name) throw new Error(st("rdNameRequired"));
      var res;
      if (current.dashboard_id || current.dashboardId) {
        var id = current.dashboard_id || current.dashboardId;
        res = await root.api("PUT", "/api/v1/report/dashboards/" + encodeURIComponent(id), body);
        var saved = (res.data && res.data.dashboard) || null;
        if (saved) current = clone(saved);
      } else {
        if (!body.code) body.code = "DASH" + Date.now().toString(36).toUpperCase();
        res = await root.api("POST", "/api/v1/report/dashboards", body);
        var created = (res.data && res.data.dashboard) || {};
        current = clone(created);
      }
      dirty = false;
      if (!silent) root.toast(st("rdSaved"), "success");
      var idNow = current && (current.dashboard_id || current.dashboardId);
      if (idNow) {
        await load(false);
        selectDashboard(idNow);
      }
      return res;
    }

    async function publish() {
      if (!current) { root.toast(st("rdSelectDashboard"), "error"); return; }
      if (!widgets.length) { root.toast(st("rdPublishNoWidgets"), "error"); return; }
      var res = await save(true);
      var id = (current && (current.dashboard_id || current.dashboardId)) || (res && res.data && res.data.dashboardId);
      await root.api("POST", "/api/v1/report/dashboards/" + encodeURIComponent(id) + "/publish", {});
      root.toast(st("rdPublished"), "success");
      await load(false);
      selectDashboard(id);
    }

    function renderPreviewWidget(rw) {
      var title = '<div class="rd-preview-title">' + esc(rw.title || typeLabel(rw.type)) + '<span class="panel-note">' + esc(typeLabel(rw.type)) + "</span></div>";
      if (rw.error) return '<div class="rd-preview-card">' + title + '<div class="empty">' + esc(rw.error) + "</div></div>";
      var data = rw.data || {};
      var body = "";
      if (rw.type === "text" || rw.type === "markdown") {
        body = '<div class="rd-preview-text">' + esc(data.text || rw.content || "") + "</div>";
      } else if (rw.type === "kpi") {
        body = '<div class="rd-preview-kpi"><strong>' + esc(data.value === null || data.value === undefined ? "—" : String(data.value)) + '</strong><span class="panel-note">' + esc((data.agg || "") + " · " + (data.column || "")) + "</span></div>";
      } else if (rw.type === "chart") {
        var labels = Array.isArray(data.labels) ? data.labels : [];
        var values = Array.isArray(data.values) ? data.values : [];
        if (!values.length) body = '<div class="empty">' + esc(st("rdNoData")) + "</div>";
        else {
          var max = Math.max.apply(null, values.map(function (v) { return Math.abs(Number(v) || 0); }).concat([1]));
          var bars = labels.slice(0, 24).map(function (label, i) {
            var val = Number(values[i]) || 0;
            var pct = Math.max(2, Math.round(Math.abs(val) / max * 100));
            return '<div class="rd-bar-col" title="' + esc(label + ": " + val) + '"><span class="rd-bar-val">' + esc(String(val)) + '</span><span class="rd-bar" style="height:' + pct + '%"></span><span class="rd-bar-label">' + esc(label) + "</span></div>";
          }).join("");
          body = '<div class="rd-bars">' + bars + "</div>";
        }
      } else if (rw.type === "table") {
        var cols = Array.isArray(data.columns) ? data.columns : [];
        var rows = Array.isArray(data.rows) ? data.rows : [];
        if (!cols.length) body = '<div class="empty">' + esc(st("rdNoData")) + "</div>";
        else {
          var shown = rows.slice(0, 20);
          body = '<div class="table-wrap"><table><thead><tr>' + cols.map(function (c) { return "<th>" + esc(c) + "</th>"; }).join("") + "</tr></thead><tbody>" +
            (shown.length ? shown.map(function (row) {
              return "<tr>" + cols.map(function (c) { var v = row ? row[c] : ""; if (v !== null && typeof v === "object") v = JSON.stringify(v); return "<td>" + esc(v === null || v === undefined ? "" : String(v)) + "</td>"; }).join("") + "</tr>";
            }).join("") : '<tr><td colspan="' + cols.length + '" class="empty">' + esc(st("rdNoData")) + "</td></tr>") + "</tbody></table></div>" +
            '<span class="panel-note">' + esc(st("rdRenderRows", { shown: shown.length, total: rows.length })) + "</span>";
        }
      } else {
        body = '<div class="empty">' + esc(st("rdNoData")) + "</div>";
      }
      return '<div class="rd-preview-card">' + title + body + "</div>";
    }

    async function preview() {
      if (!current) { root.toast(st("rdSelectDashboard"), "error"); return; }
      await save(true);
      var id = current.dashboard_id || current.dashboardId;
      var res = await root.api("POST", "/api/v1/report/dashboards/" + encodeURIComponent(id) + "/render", { preview: true });
      var data = res.data || {};
      lastPreview = data;
      var rendered = Array.isArray(data.widgets) ? data.widgets : [];
      previewEl.innerHTML = '<div class="panel-head"><h2 class="panel-title">' + esc(st("rdPreviewTitle")) + '</h2><span class="panel-note">' + esc(st("rdWidgetCount", { n: rendered.length })) + "</span></div>" +
        (rendered.length ? '<div class="rd-preview-grid">' + rendered.map(renderPreviewWidget).join("") + "</div>" : '<div class="empty">' + esc(st("rdNoWidgetsPreview")) + "</div>");
      previewEl.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }

    async function load(reselect) {
      var prevId = reselect && current ? (current.dashboard_id || current.dashboardId) : null;
      var dashRes = await root.api("GET", "/api/v1/report/dashboards?pageSize=100");
      dashboards = (dashRes.data && dashRes.data.items) || [];
      var defRes = await root.api("GET", "/api/v1/report/definitions");
      definitions = (defRes.data && defRes.data.items) || [];
      if (prevId) selectDashboard(prevId);
      else if (!current && dashboards.length) selectDashboard(dashboards[0].dashboard_id || dashboards[0].dashboardId);
      else { paintList(); if (!current) selectDashboard(null); }
    }

    function openNewModal() {
      root.openModal({
        title: st("rdNewTitle"),
        size: "sm",
        body: '<label class="field-row"><span class="field-label">' + esc(st("rdName")) + '</span><input class="input" id="rd-new-name" placeholder="' + esc(st("rdNamePlaceholder")) + '"></label>' +
          '<label class="field-row"><span class="field-label">' + esc(st("rdCode")) + '</span><input class="input" id="rd-new-code" placeholder="' + esc(st("rdCodePlaceholder")) + '"></label>',
        footer: [
          { label: st("rdCancel"), onClick: function (h) { h.close(); } },
          { label: st("rdNew"), kind: "primary", onClick: async function (h, okBtn) {
            var name = String(h.body.querySelector("#rd-new-name").value || "").trim();
            var code = String(h.body.querySelector("#rd-new-code").value || "").trim();
            if (!name) { root.toast(st("rdNameRequired"), "error"); return; }
            okBtn.disabled = true;
            try {
              var body = { name: name, code: code || ("DASH" + Date.now().toString(36).toUpperCase()), layout: { type: "grid", cols: 12, rowHeight: 80, gap: 12 }, widgets: [] };
              var res = await root.api("POST", "/api/v1/report/dashboards", body);
              var created = (res.data && res.data.dashboard) || {};
              h.close();
              root.toast(st("rdCreated"), "success");
              await load(false);
              selectDashboard(created.dashboard_id || created.dashboardId);
            } catch (error) {
              okBtn.disabled = false;
              root.toast(st("rdCreateFailed") + error.message, "error");
            }
          } }
        ]
      });
    }

    container.querySelector("#rd-refresh").addEventListener("click", function () { load(true).catch(function (e) { root.toast(st("rdLoadFailed") + e.message, "error"); }); });
    container.querySelector("#rd-table").addEventListener("click", function () { root.navigate("/system/tables/rpt_dashboard"); });
    container.querySelector("#rd-new").addEventListener("click", openNewModal);
    container.querySelector("#rd-add").addEventListener("click", function () {
      if (!current) { root.toast(st("rdSelectDashboard"), "error"); return; }
      var type = container.querySelector("#rd-add-type").value || "kpi";
      var w = blankWidget(type, widgets.length);
      var others = widgets.slice();
      var placed = false;
      for (var yy = 0; yy < 200 && !placed; yy++) {
        for (var xx = 0; xx <= layout.cols - w.w && !placed; xx++) {
          var cand = { id: w.id, x: xx, y: yy, w: w.w, h: w.h };
          if (!overlaps(cand, others)) { w.x = xx; w.y = yy; placed = true; }
        }
      }
      widgets.push(w); activeWidgetId = w.id; markDirty(); paintCanvas(); paintProps();
    });
    deleteBtn.addEventListener("click", function () {
      var w = currentWidget();
      if (!w) return;
      root.openModal({
        title: st("rdDelete"),
        size: "sm",
        body: "<div>" + esc(st("rdConfirmDelete")) + "</div>",
        footer: [
          { label: st("rdCancel"), onClick: function (h) { h.close(); } },
          { label: st("rdConfirm"), kind: "danger", onClick: function (h) {
            widgets = widgets.filter(function (x) { return x.id !== w.id; });
            activeWidgetId = null; dirty = true; h.close(); markDirty(); paintCanvas(); paintProps();
          } }
        ]
      });
    });
    nameInput.addEventListener("input", function () { if (current) { current.name = nameInput.value; markDirty(); paintList(); } });
    codeInput.addEventListener("input", function () { if (current) { current.code = codeInput.value; markDirty(); } });
    container.querySelector("#rd-save").addEventListener("click", function () {
      save(false).catch(function (e) { root.toast(st("rdSaveFailed") + e.message, "error"); });
    });
    container.querySelector("#rd-publish").addEventListener("click", function () {
      publish().catch(function (e) { root.toast(st("rdPublishFailed") + e.message, "error"); });
    });
    container.querySelector("#rd-preview-btn").addEventListener("click", function () {
      preview().catch(function (e) { root.toast(st("rdPreviewFailed") + e.message, "error"); });
    });
    window.addEventListener("resize", function () { if (current) paintCanvas(); });

    nameInput.disabled = true; codeInput.disabled = true; deleteBtn.disabled = true;
    propsBody.innerHTML = '<div class="empty">' + esc(st("rdNoWidgetSelected")) + "</div>";
    try {
      await load(false);
      if (!dashboards.length) selectDashboard(null);
    } catch (error) {
      root.toast(st("rdLoadFailed") + error.message, "error");
    }
  }

  root.registerPage("report/dashboard", renderDesigner);
  root.registerPage("generic/rpt_dashboard", renderDesigner);
})(window.hede_ERP);