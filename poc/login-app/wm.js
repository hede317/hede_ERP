(function () {
  "use strict";

  // Day 16 / Batch B-1：erp/wm 仓储核心页面（仓库设置 / 库区 / 库位 / 到货通知 / 上架规则 / 拣货规则 / 条码 / 序列号档案 / 库存报表）
  // 依赖 workspace.js 暴露的 api / openModal / confirm / toast / state / escapeHtml / i18n。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  // 六语言词条（zh / en / pt / fr / ur / bn）
  var WM_TEXTS = {
    wmAddLine: ["添加明细", "Add line", "Adicionar linha", "Ajouter une ligne", "لائن شامل کریں", "লাইন যোগ করুন"],
    wmAgingRange: ["库龄区间", "Aging range", "Faixa de idade", "Tranche d'ancienneté", "عمر کی حد", "বয়স পরিসীমা"],
    wmAllAreas: ["全部库区", "All areas", "Todas as áreas", "Toutes les zones", "تمام ایریا", "সব এরিয়া"],
    wmAllCategories: ["全部分类", "All categories", "Todas as categorias", "Toutes les catégories", "تمام کیٹیگریز", "সব শ্রেণি"],
    wmAllStatus: ["全部状态", "All statuses", "Todos os status", "Tous les statuts", "تمام حالتیں", "সব অবস্থা"],
    wmAllWarehouses: ["全部仓库", "All warehouses", "Todos os armazéns", "Tous les entrepôts", "تمام گودام", "সব গুদাম"],
    wmArea: ["库区", "Area", "Área", "Zone", "ایریا", "এরিয়া"],
    wmAreaCount: ["库区数", "Areas", "Áreas", "Zones", "ایریا کی تعداد", "এরিয়া সংখ্যা"],
    wmAreaDesc: ["维护仓库下的库区划分、库位管理与启用/冻结状态。", "Manage storage areas under warehouses, location management and enable/freeze status.", "Gerencie áreas de armazenamento por armazém, gestão de locais e status ativo/congelado.", "Gérez les zones de stockage par entrepôt, la gestion des emplacements et l'état actif/gelé.", "گودام کے تحت اسٹوریج ایریا، لوکیشن مینجمنٹ اور فعال/منجمد حالت سنبھالیں۔", "গুদামের অধীনে স্টোরেজ এরিয়া, লোকেশন ব্যবস্থাপনা ও সক্রিয়/ফ্রোজেন অবস্থা পরিচালনা করুন।"],
    wmAreaTitle: ["库区管理", "Storage Areas", "Áreas de Armazenamento", "Zones de stockage", "اسٹوریج ایریا", "স্টোরেজ এরিয়া"],
    wmArrivalDate: ["到货日期", "Arrival date", "Data de chegada", "Date d'arrivée", "آمدگی کی تاریخ", "আগমনের তারিখ"],
    wmAutoCode: ["留空自动生成", "Leave blank to auto-generate", "Deixe em branco para gerar", "Laisser vide pour générer", "خالی چھوڑیں خودکار بن جائے گا", "ফাঁকা রাখলে স্বয়ংক্রিয় হবে"],
    wmAvailableQty: ["可用数量", "Available quantity", "Quantidade disponível", "Quantité disponible", "دستیاب مقدار", "উপলব্ধ পরিমাণ"],
    wmAvgStock: ["平均库存", "Average stock", "Estoque médio", "Stock moyen", "اوسط اسٹاک", "গড় স্টক"],
    wmBarcodeCode: ["条码编码", "Barcode", "Código de barras", "Code-barres", "بارکوڈ", "বারকোড"],
    wmBarcodeDesc: ["登记外部原码与正式业务对象的绑定关系，删除仅停用映射（INACTIVE）且不回收身份。", "Register bindings between external codes and formal business objects; deleting only disables the mapping (INACTIVE) without recycling identity.", "Registre vínculos entre códigos externos e objetos de negócio; excluir apenas desativa o mapeamento (INACTIVE).", "Enregistrez les liens entre codes externes et objets métier ; supprimer désactive seulement le mappage (INACTIVE).", "بیرونی کوڈ اور رسمی کاروباری اشیا کے ربط درج کریں، حذف صرف نقشہ غیر فعال کرتا ہے۔", "বাহ্যিক কোড ও আনুষ্ঠানিক ব্যবসায়িক বস্তুর সংযোগ নিবন্ধন করুন, মুছে ফেললে শুধু ম্যাপিং নিষ্ক্রিয় হয়।"],
    wmBarcodeTitle: ["条码管理", "Barcodes", "Códigos de Barras", "Codes-barres", "بارکوڈ انتظام", "বারকোড ব্যবস্থাপনা"],
    wmBatchDone: ["已生成 {n} 个库位", "{n} locations generated", "{n} locais gerados", "{n} emplacements générés", "{n} لوکیشن بن گئے", "{n}টি লোকেশন তৈরি হয়েছে"],
    wmBatchGenerate: ["批量生成库位", "Batch generate", "Gerar em lote", "Génération groupée", "بیچ تخلیق", "ব্যাচ তৈরি"],
    wmBatchId: ["批次ID", "Batch ID", "ID do lote", "ID du lot", "بیچ آئی ڈی", "ব্যাচ আইডি"],
    wmBatchMixing: ["批次混放", "Batch mixing", "Mistura de lotes", "Mélange de lots", "بیچ مکسنگ", "ব্যাচ মেশানো"],
    wmBizId: ["业务ID", "Biz ID", "ID de negócio", "ID métier", "بزنس آئی ڈی", "ব্যবসা আইডি"],
    wmCategory: ["物料分类", "Category", "Categoria", "Catégorie", "کیٹیگری", "শ্রেণি"],
    wmCategoryName: ["分类名称", "Category name", "Nome da categoria", "Nom de la catégorie", "کیٹیگری کا نام", "শ্রেণির নাম"],
    wmCloseReason: ["终止原因", "Reason", "Motivo", "Motif", "وجہ", "কারণ"],
    wmCloseRemainder: ["终止剩余承诺", "Close remainder", "Encerrar saldo", "Clôturer le reste", "بقیہ بند کریں", "অবশিষ্ট বন্ধ করুন"],
    wmCodePrefix: ["编码前缀", "Code prefix", "Prefixo do código", "Préfixe de code", "کوڈ سابقہ", "কোড প্রিফিক্স"],
    wmColCount: ["列数", "Columns", "Colunas", "Colonnes", "کالمز", "কলাম"],
    wmContact: ["联系人", "Contact", "Contato", "Contact", "رابطہ", "যোগাযোগ"],
    wmDisabled: ["停用", "Disabled", "Desativado", "Désactivé", "غیر فعال", "নিষ্ক্রিয়"],
    wmEditArea: ["编辑库区", "Edit area", "Editar área", "Modifier la zone", "ایریا میں ترمیم", "এরিয়া সম্পাদনা"],
    wmEditBarcode: ["编辑条码", "Edit barcode", "Editar código de barras", "Modifier le code-barres", "بارکوڈ میں ترمیم", "বারকোড সম্পাদনা"],
    wmEditLocation: ["编辑库位", "Edit location", "Editar local", "Modifier l'emplacement", "لوکیشن میں ترمیم", "লোকেশন সম্পাদনা"],
    wmEditNotice: ["编辑到货通知", "Edit arrival notice", "Editar aviso de chegada", "Modifier l'avis d'arrivée", "اطلاعیہ میں ترمیم", "আগমন বিজ্ঞপ্তি সম্পাদনা"],
    wmEditPicking: ["编辑拣货规则", "Edit picking rule", "Editar regra de separação", "Modifier la règle de préparation", "چنائی قاعدہ میں ترمیم", "পিকিং নিয়ম সম্পাদনা"],
    wmEditPutaway: ["编辑上架规则", "Edit putaway rule", "Editar regra de armazenamento", "Modifier la règle de rangement", "پٹ اوے قاعدہ میں ترمیم", "পুটঅ্যাওয়ে নিয়ম সম্পাদনা"],
    wmEditSnRemark: ["编辑序列号备注", "Edit SN remark", "Editar observação do SN", "Modifier la remarque du N° de série", "SN ریمارکس میں ترمیم", "SN মন্তব্য সম্পাদনা"],
    wmEditWarehouse: ["编辑仓库", "Edit warehouse", "Editar armazém", "Modifier l'entrepôt", "گودام میں ترمیم", "গুদাম সম্পাদনা"],
    wmEligible: ["推荐资格", "Eligible", "Elegível", "Éligible", "اہلیت", "যোগ্যতা"],
    wmEnabled: ["启用", "Enabled", "Ativado", "Activé", "فعال", "সক্রিয়"],
    wmExport: ["导出 Excel", "Export Excel", "Exportar Excel", "Exporter Excel", "ایکسل برآمد کریں", "এক্সেল রপ্তানি"],
    wmFlowId: ["审批流程ID", "Approval flow ID", "ID do fluxo de aprovação", "ID du flux d'approbation", "منظوری فلو آئی ڈی", "অনুমোদন ফ্লো আইডি"],
    wmFrozenFlag: ["冻结", "Frozen", "Congelado", "Gelé", "منجمد", "হিমায়িত"],
    wmLabel: ["标签", "Label", "Etiqueta", "Étiquette", "لیبل", "লেবেল"],
    wmLabelTitle: ["追溯标签", "Trace label", "Etiqueta de rastreio", "Étiquette de traçabilité", "ٹریس لیبل", "ট্রেস লেবেল"],
    wmLayerCount: ["层数", "Layers", "Camadas", "Couches", "تہوں", "স্তর"],
    wmLines: ["到货明细", "Notice lines", "Linhas do aviso", "Lignes de l'avis", "اطلاعیہ لائنیں", "বিজ্ঞপ্তি লাইন"],
    wmLocation: ["地址位置", "Location", "Localização", "Emplacement", "مقام", "অবস্থান"],
    wmLocationDesc: ["维护仓库库位编码、类别、混放规则与启用/冻结状态，支持按库区批量生成行-列-层库位。", "Manage location codes, categories, mixing rules and enable/freeze status; supports batch generating row-column-layer locations by area.", "Gerencie códigos, categorias, regras de mistura e status ativo/congelado; suporta geração em lote linha-coluna-camada.", "Gérez codes, catégories, règles de mélange et état actif/gelé ; génération groupée ligne-colonne-couche par zone.", "لوکیشن کوڈ، کیٹیگری، مکسنگ قواعد اور حالت سنبھالیں؛ ایریا کے حساب سے قطار-کالم-تہہ تخلیق ممکن ہے۔", "লোকেশন কোড, শ্রেণি, মেশানো নিয়ম ও অবস্থা পরিচালনা করুন; এরিয়া অনুযায়ী সারি-কলাম-স্তর ব্যাচ তৈরির সুবিধা আছে।"],
    wmLocationFlag: ["库位管理", "Location management", "Gestão de locais", "Gestion des emplacements", "لوکیشن مینجمنٹ", "লোকেশন ব্যবস্থাপনা"],
    wmLocationTitle: ["库位管理", "Storage Locations", "Locais de Armazenamento", "Emplacements de stockage", "اسٹوریج لوکیشن", "স্টোরেজ লোকেশন"],
    wmLocationType: ["库位类型", "Location type", "Tipo de local", "Type d'emplacement", "لوکیشن کی قسم", "লোকেশন প্রকার"],
    wmManager: ["负责人", "Manager", "Responsável", "Responsable", "ذمہ دار", "দায়িত্বপ্রাপ্ত"],
    wmMaterialCount: ["物料种类", "Material count", "Qtd. de materiais", "Nb de matériaux", "مٹیریل اقسام", "উপাদান সংখ্যা"],
    wmMaxLoa: ["最大载重", "Max load", "Carga máx.", "Charge max", "زیادہ سے زیادہ بوجھ", "সর্বোচ্চ লোড"],
    wmMissingReasons: ["缺口原因", "Missing reasons", "Motivos pendentes", "Raisons manquantes", "کمی کی وجوہات", "ঘাটতির কারণ"],
    wmNewArea: ["新增库区", "New area", "Nova área", "Nouvelle zone", "نیا ایریا", "নতুন এরিয়া"],
    wmNewBarcode: ["新增条码", "New barcode", "Novo código de barras", "Nouveau code-barres", "نیا بارکوڈ", "নতুন বারকোড"],
    wmNewLocation: ["新增库位", "New location", "Novo local", "Nouvel emplacement", "نئی لوکیشن", "নতুন লোকেশন"],
    wmNewNotice: ["新增到货通知", "New arrival notice", "Novo aviso de chegada", "Nouvel avis d'arrivée", "نیا اطلاعیہ", "নতুন আগমন বিজ্ঞপ্তি"],
    wmNewPicking: ["新增拣货规则", "New picking rule", "Nova regra de separação", "Nouvelle règle de préparation", "نیا چنائی قاعدہ", "নতুন পিকিং নিয়ম"],
    wmNewPutaway: ["新增上架规则", "New putaway rule", "Nova regra de armazenamento", "Nouvelle règle de rangement", "نیا پٹ اوے قاعدہ", "নতুন পুটঅ্যাওয়ে নিয়ম"],
    wmNewWarehouse: ["新增仓库", "New warehouse", "Novo armazém", "Nouvel entrepôt", "نیا گودام", "নতুন গুদাম"],
    wmNo: ["否", "No", "Não", "Non", "نہیں", "না"],
    wmNoticeDesc: ["到货通知草稿 → 提交审批 → 转收货单 / 终止剩余承诺，保留全程追溯。", "Arrival notice draft -> submit -> create receipt / close remainder, keeping full traceability.", "Aviso de chegada rascunho -> enviar -> gerar recebimento / encerrar saldo.", "Avis d'arrivée brouillon -> soumettre -> créer réception / clôturer le reste.", "اطلاعیہ مسودہ → جمع کرائیں → وصولی دستاویز / بقیہ بند کریں۔", "আগমন বিজ্ঞপ্তি খসড়া → জমা → গ্রহণ দাখিল / অবশিষ্ট বন্ধ করুন।"],
    wmNoticeTitle: ["到货通知", "Arrival Notices", "Avisos de Chegada", "Avis d'arrivée", "آمدگی اطلاعیہ", "আগমন বিজ্ঞপ্তি"],
    wmOutQty: ["出库数量", "Outbound qty", "Qtd. de saída", "Qté sortie", "اخراجی مقدار", "বহির্গমন পরিমাণ"],
    wmPhone: ["电话", "Phone", "Telefone", "Téléphone", "فون", "ফোন"],
    wmPickingDesc: ["按仓库与物料分类配置 FIFO/FEFO 拣货策略及优先级。", "Configure FIFO/FEFO picking strategies and priorities by warehouse and material category.", "Configure estratégias FIFO/FEFO e prioridades por armazém e categoria.", "Configurez les stratégies FIFO/FEFO et priorités par entrepôt et catégorie.", "گودام اور کیٹیگری کے حساب سے FIFO/FEFO چنائی حکمت عملی مقرر کریں۔", "গুদাম ও শ্রেণি অনুযায়ী FIFO/FEFO পিকিং কৌশল ও অগ্রাধিকার নির্ধারণ করুন।"],
    wmPickingTitle: ["拣货规则", "Picking Rules", "Regras de Separação", "Règles de préparation", "چنائی قواعد", "পিকিং নিয়ম"],
    wmPosition: ["行列层", "Row/Col/Layer", "Linha/Col/Camada", "Ligne/Col/Couche", "قطار/کالم/تہہ", "সারি/কলাম/স্তর"],
    wmPrimaryObject: ["主对象类型", "Primary object", "Objeto principal", "Objet principal", "بنیادی آبجیکٹ", "প্রধান বস্তু"],
    wmProductMixing: ["物料混放", "Material mixing", "Mistura de materiais", "Mélange de matériaux", "مٹیریل مکسنگ", "উপাদান মেশানো"],
    wmPurOrder: ["采购订单号", "PO No.", "Nº do pedido", "N° de commande", "خریداری آرڈر نمبر", "ক্রয় আদেশ নম্বর"],
    wmPutawayDesc: ["按仓库与物料分类配置上架策略（最近空位/分类存放/先进先出）与优先级，并可按真实容量做上架推荐。", "Configure putaway strategies (nearest empty / class based / FIFO location) and priorities, and recommend locations by real capacity.", "Configure estratégias e prioridades de armazenamento e recomende locais pela capacidade real.", "Configurez les stratégies et priorités de rangement et recommandez par capacité réelle.", "پٹ اوے حکمت عملی اور ترجیح مقرر کریں اور اصل گنجائش کے مطابق لوکیشن تجویز کریں۔", "পুটঅ্যাওয়ে কৌশল ও অগ্রাধিকার নির্ধারণ করুন এবং প্রকৃত ধারণক্ষমতা অনুযায়ী লোকেশন সুপারিশ করুন।"],
    wmPutawayTitle: ["上架规则", "Putaway Rules", "Regras de Armazenamento", "Règles de rangement", "پٹ اوے قواعد", "পুটঅ্যাওয়ে নিয়ম"],
    wmQty: ["数量", "Quantity", "Quantidade", "Quantité", "مقدار", "পরিমাণ"],
    wmQtyReceivedTotal: ["到货 / 已收", "Arrived / Received", "Chegada / Recebido", "Arrivé / Reçu", "آمدگی / وصولی", "আগমন / গৃহীত"],
    wmReceive: ["转收货", "Create receipt", "Gerar recebimento", "Créer réception", "وصولی بنائیں", "গ্রহণ তৈরি"],
    wmReceiveDone: ["已生成收货单 #{id}", "Receipt #{id} created", "Recebimento #{id} gerado", "Réception #{id} créée", "وصولی دستاویز #{id} بن گئی", "গ্রহণ দাখিল #{id} তৈরি হয়েছে"],
    wmRecommend: ["上架推荐", "Recommend", "Recomendar", "Recommander", "تجویز", "সুপারিশ"],
    wmRecommendTitle: ["上架推荐试算", "Putaway recommendation", "Recomendação de armazenamento", "Recommandation de rangement", "پٹ اوے تجویز", "পুটঅ্যাওয়ে সুপারিশ"],
    wmRefresh: ["刷新", "Refresh", "Atualizar", "Actualiser", "تازہ کریں", "রিফ্রেশ"],
    wmReportAging: ["库龄分析", "Aging analysis", "Análise de idade", "Analyse d'ancienneté", "عمر کا تجزیہ", "বয়স বিশ্লেষণ"],
    wmReportDesc: ["按分类统计库存金额、库龄区间与月度周转率，数据按当前租户隔离。", "Inventory amount by category, aging buckets and monthly turnover, isolated by tenant.", "Valor de estoque por categoria, faixas de idade e giro mensal, isolados por inquilino.", "Valeur du stock par catégorie, ancienneté et rotation mensuelle, isolées par locataire.", "کیٹیگری کے حساب سے اسٹاک مالیت، عمر اور ماہانہ ٹرن اوور، ٹیننٹ کے مطابق۔", "শ্রেণি অনুযায়ী স্টক মূল্য, বয়স ও মাসিক টার্নওভার, টেন্যান্ট অনুযায়ী পৃথক।"],
    wmReportSummary: ["库存汇总", "Inventory summary", "Resumo de estoque", "Synthèse du stock", "اسٹاک خلاصہ", "স্টক সারসংক্ষেপ"],
    wmReportTitle: ["库存报表", "Inventory Reports", "Relatórios de Estoque", "Rapports de stock", "اسٹاک رپورٹس", "স্টক রিপোর্ট"],
    wmReportTurnover: ["库存周转率", "Inventory turnover", "Giro de estoque", "Rotation du stock", "اسٹاک ٹرن اوور", "স্টক টার্নওভার"],
    wmRowEnd: ["结束行号", "End row", "Linha final", "Ligne de fin", "آخری قطار", "শেষ সারি"],
    wmRowStart: ["起始行号", "Start row", "Linha inicial", "Ligne de début", "پہلی قطار", "শুরু সারি"],
    wmScanValue: ["扫码值", "Scan value", "Valor de leitura", "Valeur scannée", "اسکین ویلیو", "স্ক্যান মান"],
    wmSkuCount: ["SKU数", "SKU count", "Qtd. de SKUs", "Nb de SKU", "SKU تعداد", "SKU সংখ্যা"],
    wmSn: ["序列号", "SN", "Nº de série", "N° de série", "SN", "SN"],
    wmSnCode: ["序列号", "Serial number", "Número de série", "Numéro de série", "سیریل نمبر", "সিরিয়াল নম্বর"],
    wmSnDesc: ["序列号正式档案：仅允许修改备注/扩展属性；事实字段、库存绑定与状态由业务单据驱动，正式号码不可删除或回收。", "Formal SN archive: only remark/attributes editable; identity facts, stock binding and status are driven by business documents; formal SN cannot be deleted or recycled.", "Arquivo formal de SN: apenas observação/atributos editáveis; fatos e vínculos são controlados por documentos.", "Archive officiel des N° de série : seuls remarque/attributs modifiables ; les faits sont pilotés par les documents.", "رسمی SN آرکائیو: صرف ریمارکس/خصوصیات قابل ترمیم ہیں؛ حقائق دستاویزات سے طے ہوتے ہیں۔", "আনুষ্ঠানিক SN আর্কাইভ: শুধু মন্তব্য/বৈশিষ্ট্য সম্পাদনযোগ্য; তথ্য ডকুমেন্ট দ্বারা নিয়ন্ত্রিত।"],
    wmSnId: ["序列号ID", "SN ID", "ID do SN", "ID du N° de série", "SN آئی ڈی", "SN আইডি"],
    wmSnTitle: ["序列号档案", "Serial Number Archive", "Arquivo de Números de Série", "Archive des N° de série", "سیریل نمبر آرکائیو", "সিরিয়াল নম্বর আর্কাইভ"],
    wmSubmit: ["提交", "Submit", "Enviar", "Soumettre", "جمع کرائیں", "জমা"],
    wmTreeTitle: ["仓库树", "Warehouse tree", "Árvore de armazéns", "Arborescence des entrepôts", "گودام درخت", "গুদাম ট্রি"],
    wmTurnoverRate: ["周转率", "Turnover rate", "Giro", "Taux de rotation", "ٹرن اوور شرح", "টার্নওভার হার"],
    wmVendorNick: ["供应商简称", "Vendor alias", "Apelido do fornecedor", "Alias fournisseur", "سپلائر عرفی نام", "সরবরাহকারী ডাকনাম"],
    wmWarehouseDesc: ["维护仓库编码、名称、地址、负责人、可用面积与启停状态；停用前需先停用其下属库区。", "Manage warehouse code, name, location, manager, area and status; disable child areas before disabling a warehouse.", "Gerencie código, nome, localização, responsável, área e status do armazém.", "Gérez code, nom, emplacement, responsable, surface et statut de l'entrepôt.", "گودام کوڈ، نام، مقام، ذمہ دار، رقبہ اور حالت سنبھالیں۔", "গুদাম কোড, নাম, অবস্থান, দায়িত্বপ্রাপ্ত, এলাকা ও অবস্থা পরিচালনা করুন।"],
    wmWarehouseTitle: ["仓库设置", "Warehouses", "Armazéns", "Entrepôts", "گودام ترتیبات", "গুদাম সেটিংস"],
    wmYes: ["是", "Yes", "Sim", "Oui", "ہاں", "হ্যাঁ"],
    colMonths: ["月份", "Month", "Mês", "Mois", "مہینہ", "মাস"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM_TEXTS).forEach(function (key) {
      codes.forEach(function (code, idx) { dict[code][key] = WM_TEXTS[key][idx]; });
    });
    if (i18n.extend) i18n.extend(dict);
  })();

  var optionsCache = null;

  async function fetchOptions(force) {
    if (optionsCache && !force) return optionsCache;
    var body = await api("GET", "/api/v1/erp/common/options");
    optionsCache = body.data || {};
    return optionsCache;
  }

  function pageHead(title, desc, actionsHtml) {
    return (
      '<div class="page-head"><div><h1>' + esc(title) + "</h1><p>" + esc(desc) + "</p></div>" +
      (actionsHtml ? '<div class="page-head-actions">' + actionsHtml + "</div>" : "") +
      "</div>"
    );
  }

  function fieldHtml(labelText, controlHtml, opts) {
    opts = opts || {};
    return (
      '<label class="field-row' + (opts.full ? " field-row--full" : "") + '">' +
      '<span class="field-label">' + esc(labelText) + (opts.required ? '<span class="req">*</span>' : "") + "</span>" +
      controlHtml +
      "</label>"
    );
  }

  function optionsHtml(list, selected) {
    var sel = selected === null || selected === undefined ? "" : String(selected);
    return (list || [])
      .map(function (o) {
        return '<option value="' + esc(String(o.value)) + '"' + (String(o.value) === sel ? " selected" : "") + ">" + esc(o.label) + "</option>";
      })
      .join("");
  }

  function selectHtml(id, list, selected) {
    return '<select class="select" id="' + esc(id) + '">' + optionsHtml(list, selected) + "</select>";
  }

  function pagerHtml(prefix, page, pages, total) {
    return (
      '<div class="pager">' +
      "<span>" + esc(t("totalRecords", { n: total })) + "</span>" +
      '<div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="' + prefix + '-prev"' + (page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="' + prefix + '-next"' + (page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button>" +
      "</div></div>"
    );
  }

  function bindPager(container, prefix, state, pages, reload) {
    var prev = container.querySelector("#" + prefix + "-prev");
    var next = container.querySelector("#" + prefix + "-next");
    if (prev) prev.addEventListener("click", function () { if (state.page > 1) { state.page -= 1; reload(); } });
    if (next) next.addEventListener("click", function () { if (state.page < pages) { state.page += 1; reload(); } });
  }

  function bindSearch(container, prefix, state, reload, extra) {
    var input = container.querySelector("#" + prefix + "-search");
    var go = function () {
      state.keyword = input.value.trim();
      state.page = 1;
      reload();
    };
    container.querySelector("#" + prefix + "-search-btn").addEventListener("click", go);
    if (input) input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    var reset = container.querySelector("#" + prefix + "-reset-btn");
    if (reset) reset.addEventListener("click", function () {
      state.keyword = "";
      if (extra) extra(state);
      state.page = 1;
      reload();
    });
  }

  function formatQty(value) {
    var num = Number(value);
    if (!isFinite(num)) return "—";
    return String(parseFloat(num.toFixed(6)));
  }

  function dateOnly(value) {
    return value ? String(value).slice(0, 10) : "—";
  }

  function todayStr() {
    var d = new Date();
    var pad = function (n) { return n < 10 ? "0" + n : String(n); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
  }

  function statusTag(status) {
    var text = status === null || status === undefined || status === "" ? "—" : String(status);
    var cls = "tag--info";
    if (/^(DRAFT|INACTIVE|CLOSED|SCRAP|SCRAPPED|CANCELLED|DISABLED)$/.test(text)) cls = "tag--muted";
    else if (/^(APPROVED|ACTIVE|CONFIRMED|COMPLETED|IN_STOCK)$/.test(text)) cls = "tag--ok";
    else if (/^(REJECTED|FAILED)$/.test(text)) cls = "tag--danger";
    return '<span class="tag ' + cls + '">' + esc(text) + "</span>";
  }

  function flagTag(value) {
    var on = Number(value) === 1;
    return '<span class="tag ' + (on ? "tag--ok" : "tag--muted") + '">' + esc(on ? t("wmEnabled") : t("wmDisabled")) + "</span>";
  }

  function whOptions(opts, includeAll) {
    var list = (opts.warehouses || []).map(function (w) {
      return { value: String(w.warehouse_id), label: (w.warehouse_code || "") + " " + (w.warehouse_name || "") };
    });
    if (includeAll) list.unshift({ value: "", label: t("wmAllWarehouses") });
    return list;
  }

  function materialOptions(opts, includeEmpty) {
    var list = (opts.materials || []).map(function (m) {
      return { value: String(m.material_id), label: (m.material_code || "") + " " + (m.material_name || "") };
    });
    if (includeEmpty) list.unshift({ value: "", label: "—" });
    return list;
  }

  function categoryOptions(opts, includeAll) {
    var list = (opts.categories || []).map(function (c) {
      return { value: String(c.category_id), label: (c.category_code || "") + " " + (c.category_name || "") };
    });
    if (includeAll) list.unshift({ value: "", label: t("wmAllCategories") });
    return list;
  }

  async function loadAreasByWarehouse(whId) {
    if (!whId) return [];
    var body = await api("GET", "/api/v1/erp/wm/storagearea/list-by-warehouse/" + encodeURIComponent(whId));
    return (body.data || []).map(function (a) {
      return { value: String(a.area_id), label: (a.area_code || "") + " " + (a.area_name || "") };
    });
  }

  async function downloadXlsx(path, filename) {
    var url = root.apiBase + path + (path.indexOf("?") >= 0 ? "&" : "?") + "lang=" + encodeURIComponent(i18n.current());
    var res = await fetch(url, {
      method: "POST",
      headers: { Authorization: "Bearer " + root.state.token, "Content-Type": "application/json" },
      body: "{}",
    });
    if (!res.ok) {
      var msg = "HTTP " + res.status;
      try { var j = await res.json(); msg = j.error || j.msg || msg; } catch (e) { /* ignore */ }
      throw new Error(msg);
    }
    var blob = await res.blob();
    var href = URL.createObjectURL(blob);
    var a = document.createElement("a");
    a.href = href;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    setTimeout(function () { URL.revokeObjectURL(href); }, 1000);
  }

  function enumSelect(id, pairs, selected) {
    return selectHtml(id, pairs.map(function (p) { return { value: p[0], label: p[1] }; }), selected);
  }

  // ==================== 1. 仓库设置 /wm/warehouse ====================
  var whState = { page: 1, keyword: "" };

  async function renderWarehouses(container) {
    var query = "?page=" + whState.page + "&pageSize=10&keyword=" + encodeURIComponent(whState.keyword);
    var body = await api("GET", "/api/v1/erp/wm/warehouse/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && whState.page > 1) { whState.page = 1; return renderWarehouses(container); }
    var reload = function () { return renderWarehouses(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (can("wm:warehouse:query") || can("wm:warehouse:list")) actions += '<button type="button" class="btn-link" data-act="twin" data-id="' + esc(String(r.warehouse_id)) + '">' + esc(t("wmTwin")) + "</button>";
      if (can("wm:warehouse:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(String(r.warehouse_id)) + '">' + esc(t("edit")) + "</button>";
      if (can("wm:warehouse:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(String(r.warehouse_id)) + '">' + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.warehouse_code || "—") + "</td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        "<td>" + esc(r.location || "—") + "</td>" +
        "<td>" + esc(r.manager || "—") + "</td>" +
        '<td class="num">' + esc(r.area_count === null || r.area_count === undefined ? 0 : r.area_count) + "</td>" +
        "<td>" + flagTag(r.status) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    var head = "";
    if (can("wm:warehouse:add")) head += '<button type="button" class="btn btn--primary" id="wh-new-btn">' + esc(t("wmNewWarehouse")) + "</button>";
    head += '<button type="button" class="btn" id="wh-tree-btn">' + esc(t("wmTreeTitle")) + "</button>";
    if (can("wm:warehouse:export")) head += '<button type="button" class="btn" id="wh-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wmWarehouseTitle"), t("wmWarehouseDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="wh-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(whState.keyword) + '">' +
      '<button type="button" class="btn" id="wh-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="wh-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colCode")) + "</th><th>" + esc(t("colName")) + "</th><th>" + esc(t("wmLocation")) + "</th><th>" + esc(t("wmManager")) + "</th>" +
      '<th class="num">' + esc(t("wmAreaCount")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("wh", whState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#wh-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openWarehouseEditor(null, reload); });
    container.querySelector("#wh-tree-btn").addEventListener("click", openWarehouseTree);
    var expBtn = container.querySelector("#wh-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/warehouse/export?keyword=" + encodeURIComponent(whState.keyword), "warehouses.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    bindSearch(container, "wh", whState, reload);
    bindPager(container, "wh", whState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.warehouse_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[id];
        try {
          if (act === "twin" && root.wmOpenTwin) { root.wmOpenTwin(id, row ? row.warehouse_name : ""); return; }
          if (act === "edit") { openWarehouseEditor(row, reload); return; }
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/erp/wm/warehouse/" + encodeURIComponent(id));
          root.toast(t("deletedOk"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openWarehouseEditor(row, onDone) {
    var isEdit = !!row;
    root.openModal({
      title: isEdit ? t("wmEditWarehouse") : t("wmNewWarehouse"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("colCode"), '<input class="input" id="wh-code" placeholder="' + esc(t("wmAutoCode")) + '" value="' + esc(row ? row.warehouse_code || "" : "") + '">') +
        fieldHtml(t("colName"), '<input class="input" id="wh-name" value="' + esc(row ? row.warehouse_name || "" : "") + '">', { required: true }) +
        fieldHtml(t("wmLocation"), '<input class="input" id="wh-location" value="' + esc(row ? row.location || "" : "") + '">') +
        fieldHtml(t("wmManager"), '<input class="input" id="wh-manager" value="' + esc(row ? row.manager || "" : "") + '">') +
        fieldHtml(t("colStatus"), enumSelect("wh-status", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.status : 1)) +
        fieldHtml(t("wmArea"), '<input class="input input--num" id="wh-area" inputmode="decimal" value="' + esc(row ? row.area || "" : "") + '">') +
        fieldHtml(t("colRemark"), '<input class="input" id="wh-remark" value="' + esc(row ? row.remark || "" : "") + '">', { full: true }) +
        '</div><p class="modal-error" id="wh-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "wh-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#wh-error");
            errEl.textContent = "";
            var payload = {
              warehouseCode: h.body.querySelector("#wh-code").value.trim(),
              warehouseName: h.body.querySelector("#wh-name").value.trim(),
              location: h.body.querySelector("#wh-location").value.trim(),
              manager: h.body.querySelector("#wh-manager").value.trim(),
              status: h.body.querySelector("#wh-status").value,
              area: h.body.querySelector("#wh-area").value.trim(),
              remark: h.body.querySelector("#wh-remark").value.trim(),
            };
            if (!payload.warehouseName) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/warehouse", Object.assign({ warehouseId: row.warehouse_id }, payload));
              else await api("POST", "/api/v1/erp/wm/warehouse", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  async function openWarehouseTree() {
    var body = await api("GET", "/api/v1/erp/wm/warehouse/tree");
    var list = body.data || [];
    var html = list.map(function (w) {
      var areas = w.children || [];
      var areaHtml = areas.map(function (a) {
        var locs = a.children || [];
        return '<div style="margin:6px 0 6px 18px"><strong>' + esc(a.area_code || "") + " " + esc(a.area_name || "") + '</strong> <span class="tag tag--muted">' + locs.length + "</span>" +
          (locs.length ? '<div style="margin-left:16px;color:var(--text-muted)">' + locs.slice(0, 30).map(function (l) { return esc(l.location_code || ""); }).join("、") + (locs.length > 30 ? "…" : "") + "</div>" : "") + "</div>";
      }).join("");
      return '<div class="panel" style="margin-bottom:10px;padding:10px 14px"><strong>' + esc(w.warehouse_code || "") + " " + esc(w.warehouse_name || "") + '</strong> <span class="tag tag--info">' + areas.length + "</span>" + (areaHtml || '<div class="panel-note" style="margin-left:18px">' + esc(t("noData")) + "</div>") + "</div>";
    }).join("");
    root.openModal({
      title: t("wmTreeTitle"),
      size: "lg",
      body: '<div>' + (html || '<div class="empty">' + esc(t("noData")) + "</div>") + "</div>",
      footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
    });
  }
  root.registerPage("erp/wm_warehouse/index", renderWarehouses);

  // ==================== 2. 库区管理 /wm/storage-area ====================
  var areaState = { page: 1, keyword: "", warehouseId: "" };

  async function renderStorageAreas(container) {
    var opts = await fetchOptions();
    var query = "?page=" + areaState.page + "&pageSize=10&keyword=" + encodeURIComponent(areaState.keyword) +
      (areaState.warehouseId ? "&warehouseId=" + encodeURIComponent(areaState.warehouseId) : "");
    var body = await api("GET", "/api/v1/erp/wm/storagearea/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && areaState.page > 1) { areaState.page = 1; return renderStorageAreas(container); }
    var reload = function () { return renderStorageAreas(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (can("wm:storagearea:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(String(r.area_id)) + '">' + esc(t("edit")) + "</button>";
      if (can("wm:storagearea:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(String(r.area_id)) + '">' + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.area_code || "—") + "</td>" +
        "<td>" + esc(r.area_name || "—") + "</td>" +
        "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
        "<td>" + flagTag(r.location_flag) + "</td>" +
        "<td>" + flagTag(r.enable_flag) + "</td>" +
        "<td>" + flagTag(r.frozen_flag) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    var head = "";
    if (can("wm:storagearea:add")) head += '<button type="button" class="btn btn--primary" id="ar-new-btn">' + esc(t("wmNewArea")) + "</button>";
    if (can("wm:storagearea:export")) head += '<button type="button" class="btn" id="ar-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wmAreaTitle"), t("wmAreaDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="ar-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(areaState.keyword) + '">' +
      '<select class="select" id="ar-wh-filter">' + optionsHtml(whOptions(opts, true), areaState.warehouseId) + "</select>" +
      '<button type="button" class="btn" id="ar-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="ar-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colCode")) + "</th><th>" + esc(t("colName")) + "</th><th>" + esc(t("colWarehouse")) + "</th>" +
      "<th>" + esc(t("wmLocationFlag")) + "</th><th>" + esc(t("wmEnabled")) + "</th><th>" + esc(t("wmFrozenFlag")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("ar", areaState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#ar-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openAreaEditor(opts, null, reload); });
    var expBtn = container.querySelector("#ar-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/storagearea/export?keyword=" + encodeURIComponent(areaState.keyword) + (areaState.warehouseId ? "&warehouseId=" + encodeURIComponent(areaState.warehouseId) : ""), "storage-areas.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#ar-wh-filter").addEventListener("change", function (e) { areaState.warehouseId = e.target.value; areaState.page = 1; reload(); });
    bindSearch(container, "ar", areaState, reload, function (s) { s.warehouseId = ""; });
    bindPager(container, "ar", areaState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.area_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "edit") { openAreaEditor(opts, byId[id], reload); return; }
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/erp/wm/storagearea/" + encodeURIComponent(id));
          root.toast(t("deletedOk"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openAreaEditor(opts, row, onDone) {
    var isEdit = !!row;
    root.openModal({
      title: isEdit ? t("wmEditArea") : t("wmNewArea"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("colWarehouse"), selectHtml("ar-wh", whOptions(opts, false), row ? row.warehouse_id : ""), { required: true }) +
        fieldHtml(t("colCode"), '<input class="input" id="ar-code" placeholder="' + esc(t("wmAutoCode")) + '" value="' + esc(row ? row.area_code || "" : "") + '">') +
        fieldHtml(t("colName"), '<input class="input" id="ar-name" value="' + esc(row ? row.area_name || "" : "") + '">', { required: true }) +
        fieldHtml(t("wmLocationFlag"), enumSelect("ar-locflag", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.location_flag : 1)) +
        fieldHtml(t("wmEnabled"), enumSelect("ar-enable", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.enable_flag : 1)) +
        fieldHtml(t("wmFrozenFlag"), enumSelect("ar-frozen", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.frozen_flag : 0)) +
        fieldHtml(t("colRemark"), '<input class="input" id="ar-remark" value="' + esc(row ? row.remark || "" : "") + '">', { full: true }) +
        '</div><p class="modal-error" id="ar-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "ar-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#ar-error");
            errEl.textContent = "";
            var payload = {
              warehouseId: h.body.querySelector("#ar-wh").value,
              areaCode: h.body.querySelector("#ar-code").value.trim(),
              areaName: h.body.querySelector("#ar-name").value.trim(),
              locationFlag: h.body.querySelector("#ar-locflag").value,
              enableFlag: h.body.querySelector("#ar-enable").value,
              frozenFlag: h.body.querySelector("#ar-frozen").value,
              remark: h.body.querySelector("#ar-remark").value.trim(),
            };
            if (!payload.warehouseId || !payload.areaName) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/storagearea", Object.assign({ areaId: row.area_id }, payload));
              else await api("POST", "/api/v1/erp/wm/storagearea", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }
  root.registerPage("erp/wm_storage_area/index", renderStorageAreas);

  // ==================== 3. 库位管理 /wm/storage-location ====================
  var locState = { page: 1, keyword: "", warehouseId: "", areaId: "" };

  async function renderStorageLocations(container) {
    var opts = await fetchOptions();
    var areas = locState.warehouseId ? await loadAreasByWarehouse(locState.warehouseId) : [];
    if (locState.areaId && !areas.some(function (a) { return String(a.value) === String(locState.areaId); })) locState.areaId = "";
    var query = "?page=" + locState.page + "&pageSize=10&keyword=" + encodeURIComponent(locState.keyword) +
      (locState.warehouseId ? "&warehouseId=" + encodeURIComponent(locState.warehouseId) : "") +
      (locState.areaId ? "&areaId=" + encodeURIComponent(locState.areaId) : "");
    var body = await api("GET", "/api/v1/erp/wm/storagelocation/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && locState.page > 1) { locState.page = 1; return renderStorageLocations(container); }
    var reload = function () { return renderStorageLocations(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (can("wm:storagelocation:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(String(r.location_id)) + '">' + esc(t("edit")) + "</button>";
      if (can("wm:storagelocation:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(String(r.location_id)) + '">' + esc(t("delete")) + "</button>";
      var pos = [r.row_num !== null && r.row_num !== undefined ? "R" + r.row_num : "", r.col ? "C" + r.col : "", r.layer ? "L" + r.layer : ""].filter(Boolean).join(" ") || "—";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.location_code || "—") + "</td>" +
        "<td>" + esc(r.location_name || "—") + "</td>" +
        "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
        "<td>" + esc((r.area_code || "") + " " + (r.area_name || "")) + "</td>" +
        '<td class="mono">' + esc(pos) + "</td>" +
        "<td>" + flagTag(r.enable_flag) + "</td>" +
        "<td>" + flagTag(r.frozen_flag) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    var head = "";
    if (can("wm:storagelocation:add")) head += '<button type="button" class="btn btn--primary" id="lc-new-btn">' + esc(t("wmNewLocation")) + "</button>";
    if (can("wm:storagelocation:add")) head += '<button type="button" class="btn" id="lc-batch-btn">' + esc(t("wmBatchGenerate")) + "</button>";
    if (can("wm:storagelocation:export")) head += '<button type="button" class="btn" id="lc-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wmLocationTitle"), t("wmLocationDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="lc-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(locState.keyword) + '">' +
      '<select class="select" id="lc-wh-filter">' + optionsHtml(whOptions(opts, true), locState.warehouseId) + "</select>" +
      '<select class="select" id="lc-area-filter">' + optionsHtml([{ value: "", label: t("wmAllAreas") }].concat(areas), locState.areaId) + "</select>" +
      '<button type="button" class="btn" id="lc-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="lc-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colCode")) + "</th><th>" + esc(t("colName")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("wmArea")) + "</th>" +
      "<th>" + esc(t("wmPosition")) + "</th><th>" + esc(t("wmEnabled")) + "</th><th>" + esc(t("wmFrozenFlag")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("lc", locState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#lc-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openLocationEditor(opts, null, reload); });
    var batchBtn = container.querySelector("#lc-batch-btn");
    if (batchBtn) batchBtn.addEventListener("click", function () { openBatchGenerate(opts, reload); });
    var expBtn = container.querySelector("#lc-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try {
        await downloadXlsx("/api/v1/erp/wm/storagelocation/export?keyword=" + encodeURIComponent(locState.keyword) +
          (locState.warehouseId ? "&warehouseId=" + encodeURIComponent(locState.warehouseId) : "") +
          (locState.areaId ? "&areaId=" + encodeURIComponent(locState.areaId) : ""), "storage-locations.xlsx");
        root.toast(t("savedOk"), "success");
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#lc-wh-filter").addEventListener("change", function (e) { locState.warehouseId = e.target.value; locState.areaId = ""; locState.page = 1; reload(); });
    container.querySelector("#lc-area-filter").addEventListener("change", function (e) { locState.areaId = e.target.value; locState.page = 1; reload(); });
    bindSearch(container, "lc", locState, reload, function (s) { s.warehouseId = ""; s.areaId = ""; });
    bindPager(container, "lc", locState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.location_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "edit") { openLocationEditor(opts, byId[id], reload); return; }
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/erp/wm/storagelocation/" + encodeURIComponent(id));
          root.toast(t("deletedOk"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openLocationEditor(opts, row, onDone) {
    var isEdit = !!row;
    var initWh = row ? String(row.warehouse_id || "") : "";
    var areas = await loadAreasByWarehouse(initWh);
    root.openModal({
      title: isEdit ? t("wmEditLocation") : t("wmNewLocation"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("colWarehouse"), selectHtml("lc-wh", whOptions(opts, false), initWh), { required: true }) +
        fieldHtml(t("wmArea"), selectHtml("lc-area", areas, row ? row.area_id : ""), { required: true }) +
        fieldHtml(t("colCode"), '<input class="input" id="lc-code" placeholder="' + esc(t("wmAutoCode")) + '" value="' + esc(row ? row.location_code || "" : "") + '">') +
        fieldHtml(t("colName"), '<input class="input" id="lc-name" value="' + esc(row ? row.location_name || "" : "") + '">') +
        fieldHtml(t("wmLocationType"), '<input class="input" id="lc-type" value="' + esc(row ? row.location_type || "" : "") + '">') +
        fieldHtml(t("wmMaxLoa"), '<input class="input input--num" id="lc-maxloa" inputmode="decimal" value="' + esc(row && row.max_loa !== null && row.max_loa !== undefined ? row.max_loa : "") + '">') +
        fieldHtml(t("wmProductMixing"), enumSelect("lc-pmix", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.product_mixing : 0)) +
        fieldHtml(t("wmBatchMixing"), enumSelect("lc-bmix", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.batch_mixing : 0)) +
        fieldHtml(t("wmEnabled"), enumSelect("lc-enable", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.enable_flag : 1)) +
        fieldHtml(t("wmFrozenFlag"), enumSelect("lc-frozen", [["1", t("wmEnabled")], ["0", t("wmDisabled")]], row ? row.frozen_flag : 0)) +
        fieldHtml(t("colRemark"), '<input class="input" id="lc-remark" value="' + esc(row ? row.remark || "" : "") + '">', { full: true }) +
        '</div><p class="modal-error" id="lc-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "lc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#lc-error");
            errEl.textContent = "";
            var payload = {
              areaId: h.body.querySelector("#lc-area").value,
              locationCode: h.body.querySelector("#lc-code").value.trim(),
              locationName: h.body.querySelector("#lc-name").value.trim(),
              locationType: h.body.querySelector("#lc-type").value.trim(),
              maxLoa: h.body.querySelector("#lc-maxloa").value.trim(),
              productMixing: h.body.querySelector("#lc-pmix").value,
              batchMixing: h.body.querySelector("#lc-bmix").value,
              enableFlag: h.body.querySelector("#lc-enable").value,
              frozenFlag: h.body.querySelector("#lc-frozen").value,
              remark: h.body.querySelector("#lc-remark").value.trim(),
            };
            if (!payload.areaId) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/storagelocation", Object.assign({ locationId: row.location_id }, payload));
              else await api("POST", "/api/v1/erp/wm/storagelocation", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var whSel = document.getElementById("lc-wh");
    if (whSel) whSel.addEventListener("change", async function () {
      var list = await loadAreasByWarehouse(whSel.value);
      var areaSel = document.getElementById("lc-area");
      if (areaSel) areaSel.innerHTML = optionsHtml(list, "");
    });
  }

  async function openBatchGenerate(opts, onDone) {
    var initWh = opts.warehouses && opts.warehouses[0] ? String(opts.warehouses[0].warehouse_id) : "";
    var areas = await loadAreasByWarehouse(initWh);
    root.openModal({
      title: t("wmBatchGenerate"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("colWarehouse"), selectHtml("bg-wh", whOptions(opts, false), initWh), { required: true }) +
        fieldHtml(t("wmArea"), selectHtml("bg-area", areas, areas[0] ? areas[0].value : ""), { required: true }) +
        fieldHtml(t("wmRowStart"), '<input class="input input--num" id="bg-rs" inputmode="numeric" value="1">', { required: true }) +
        fieldHtml(t("wmRowEnd"), '<input class="input input--num" id="bg-re" inputmode="numeric" value="2">', { required: true }) +
        fieldHtml(t("wmColCount"), '<input class="input input--num" id="bg-col" inputmode="numeric" value="2">', { required: true }) +
        fieldHtml(t("wmLayerCount"), '<input class="input input--num" id="bg-layer" inputmode="numeric" value="1">', { required: true }) +
        fieldHtml(t("wmCodePrefix"), '<input class="input" id="bg-prefix" placeholder="' + esc(t("wmAutoCode")) + '">') +
        fieldHtml(t("wmLocationType"), '<input class="input" id="bg-type">') +
        '</div><p class="modal-error" id="bg-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("wmBatchGenerate"), kind: "primary", id: "bg-run",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#bg-error");
            errEl.textContent = "";
            var payload = {
              areaId: h.body.querySelector("#bg-area").value,
              rowStart: h.body.querySelector("#bg-rs").value.trim(),
              rowEnd: h.body.querySelector("#bg-re").value.trim(),
              colCount: h.body.querySelector("#bg-col").value.trim(),
              layerCount: h.body.querySelector("#bg-layer").value.trim(),
              codePrefix: h.body.querySelector("#bg-prefix").value.trim(),
              locationType: h.body.querySelector("#bg-type").value.trim(),
            };
            if (!payload.areaId || !payload.rowStart || !payload.rowEnd || !payload.colCount) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              var res = await api("POST", "/api/v1/erp/wm/storagelocation/batch-generate", payload);
              root.toast(t("wmBatchDone", { n: (res.data === null || res.data === undefined) ? 0 : res.data }), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var whSel = document.getElementById("bg-wh");
    if (whSel) whSel.addEventListener("change", async function () {
      var list = await loadAreasByWarehouse(whSel.value);
      var areaSel = document.getElementById("bg-area");
      if (areaSel) areaSel.innerHTML = optionsHtml(list, "");
    });
  }
  root.registerPage("erp/wm_storage_location/index", renderStorageLocations);

  // ==================== 4. 到货通知 /wm/arrival-notice ====================
  var anState = { page: 1, keyword: "", status: "" };

  async function renderArrivalNotices(container) {
    var query = "?page=" + anState.page + "&pageSize=10&keyword=" + encodeURIComponent(anState.keyword) +
      (anState.status ? "&status=" + encodeURIComponent(anState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/arrivalnotice/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && anState.page > 1) { anState.page = 1; return renderArrivalNotices(container); }
    var reload = function () { return renderArrivalNotices(container); };
    var rows = items.map(function (r) {
      var st = String(r.status || "");
      var actions = "";
      var id = esc(String(r.notice_id));
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:arrivalnotice:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + id + '">' + esc(t("edit")) + "</button>";
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:arrivalnotice:submit")) actions += '<button type="button" class="btn-link" data-act="submit" data-id="' + id + '">' + esc(t("wmSubmit")) + "</button>";
      if ((st === "APPROVED" || st === "PARTIAL_RECEIVED") && can("wm:arrivalnotice:edit")) actions += '<button type="button" class="btn-link" data-act="receive" data-id="' + id + '">' + esc(t("wmReceive")) + "</button>";
      if ((st === "APPROVED" || st === "PARTIAL_RECEIVED") && can("wm:arrivalnotice:edit")) actions += '<button type="button" class="btn-link" data-act="close" data-id="' + id + '">' + esc(t("wmCloseRemainder")) + "</button>";
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:arrivalnotice:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + id + '">' + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.notice_code || "—") + "</td>" +
        "<td>" + esc(r.notice_name || "—") + "</td>" +
        '<td class="mono">' + esc(r.pur_order_code || "—") + "</td>" +
        "<td>" + esc(r.vendor_name || "—") + "</td>" +
        '<td class="mono">' + esc(dateOnly(r.arrival_date)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.total_qty || 0)) + " / " + esc(formatQty(r.received_qty || 0)) + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    var head = "";
    if (can("wm:arrivalnotice:add")) head += '<button type="button" class="btn btn--primary" id="an-new-btn">' + esc(t("wmNewNotice")) + "</button>";
    if (can("wm:arrivalnotice:export")) head += '<button type="button" class="btn" id="an-export-btn">' + esc(t("wmExport")) + "</button>";
    if (can("wm:arrivalnotice:query")) head += '<button type="button" class="btn" id="an-cert-btn">' + esc(t("wmCertWorkbench")) + "</button>";
    container.innerHTML =
      pageHead(t("wmNoticeTitle"), t("wmNoticeDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="an-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(anState.keyword) + '">' +
      '<select class="select" id="an-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") },
        { value: "DRAFT", label: "DRAFT" },
        { value: "APPROVED", label: "APPROVED" },
        { value: "PARTIAL_RECEIVED", label: "PARTIAL_RECEIVED" },
        { value: "CLOSED", label: "CLOSED" },
      ], anState.status) + "</select>" +
      '<button type="button" class="btn" id="an-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="an-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colCode")) + "</th><th>" + esc(t("colName")) + "</th><th>" + esc(t("wmPurOrder")) + "</th><th>" + esc(t("colVendor")) + "</th>" +
      "<th>" + esc(t("wmArrivalDate")) + "</th><th>" + esc(t("wmQtyReceivedTotal")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("an", anState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#an-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openNoticeEditor(null, reload); });
    var certBtn = container.querySelector("#an-cert-btn");
    if (certBtn) certBtn.addEventListener("click", function () {
      if (root.wmOpenCertifiedWorkbench) root.wmOpenCertifiedWorkbench("arrivalnotice");
    });
    var expBtn = container.querySelector("#an-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/arrivalnotice/export?keyword=" + encodeURIComponent(anState.keyword) + (anState.status ? "&status=" + encodeURIComponent(anState.status) : ""), "arrival-notices.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#an-status-filter").addEventListener("change", function (e) { anState.status = e.target.value; anState.page = 1; reload(); });
    bindSearch(container, "an", anState, reload, function (s) { s.status = ""; });
    bindPager(container, "an", anState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.notice_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[id];
        try {
          if (act === "edit") { openNoticeEditor(row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/arrivalnotice/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          if (act === "submit") {
            openSubmitModal(row, reload);
            return;
          }
          if (act === "receive") {
            var res = await api("POST", "/api/v1/erp/wm/arrivalnotice/" + encodeURIComponent(id) + "/receive", {});
            root.toast(t("wmReceiveDone", { id: (res && res.data !== null && res.data !== undefined) ? res.data : "" }), "success");
            await reload();
            return;
          }
          if (act === "close") {
            root.openModal({
              title: t("wmCloseRemainder"),
              body: '<label class="field-row field-row--full"><span class="field-label">' + esc(t("wmCloseReason")) + '<span class="req">*</span></span><textarea class="input" id="cl-reason" rows="3"></textarea></label><p class="modal-error" id="cl-error"></p>',
              footer: [
                { label: t("cancel"), onClick: function (h) { h.close(); } },
                {
                  label: t("wmSubmit"), kind: "primary", id: "cl-save",
                  onClick: async function (h, btn) {
                    var errEl = h.body.querySelector("#cl-error");
                    errEl.textContent = "";
                    var reason = h.body.querySelector("#cl-reason").value.trim();
                    if (!reason) { errEl.textContent = t("billRequired"); return; }
                    btn.disabled = true;
                    try {
                      await api("PUT", "/api/v1/erp/wm/arrivalnotice/" + encodeURIComponent(id) + "/close-remainder", { reason: reason });
                      root.toast(t("savedOk"), "success");
                      h.close();
                      await reload();
                    } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
                  },
                },
              ],
            });
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  function openSubmitModal(row, onDone) {
    root.openModal({
      title: t("wmSubmit"),
      body:
        '<div class="form-grid">' +
        fieldHtml(t("wmFlowId"), '<input class="input input--num" id="sb-flow" inputmode="numeric" value="' + esc(row && row.select_flow_id ? row.select_flow_id : 1) + '">', { required: true }) +
        '</div><p class="modal-error" id="sb-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("wmSubmit"), kind: "primary", id: "sb-run",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#sb-error");
            errEl.textContent = "";
            var flow = h.body.querySelector("#sb-flow").value.trim();
            if (!flow) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/arrivalnotice/" + encodeURIComponent(String(row.notice_id)) + "/submit", { selectFlowId: flow });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  function noticeLineRowHtml(opts, line) {
    line = line || {};
    return (
      '<div class="an-line" style="display:flex;gap:8px;align-items:center;margin-bottom:6px">' +
      '<select class="select an-line-material" style="flex:2">' + optionsHtml(materialOptions(opts, false), line.material_id || "") + "</select>" +
      '<input class="input input--num an-line-qty" style="flex:1" inputmode="decimal" placeholder="' + esc(t("colQuantity")) + '" value="' + esc(line.quantity_arrival !== undefined && line.quantity_arrival !== null ? formatQty(line.quantity_arrival) : "") + '">' +
      '<input class="input an-line-remark" style="flex:2" placeholder="' + esc(t("colRemark")) + '" value="' + esc(line.remark || "") + '">' +
      '<button type="button" class="btn btn--sm an-line-remove">×</button>' +
      "</div>"
    );
  }

  async function openNoticeEditor(row, onDone) {
    var isEdit = !!row;
    var opts = await fetchOptions();
    var detail = row;
    if (isEdit) {
      try {
        var d = await api("GET", "/api/v1/erp/wm/arrivalnotice/" + encodeURIComponent(String(row.notice_id)));
        detail = d.data || row;
      } catch (e) { detail = row; }
    }
    var lines = (detail && detail.lines) || [];
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("colCode"), '<input class="input" id="an-code" placeholder="' + esc(t("wmAutoCode")) + '" value="' + esc(detail ? detail.notice_code || "" : "") + '">') +
      fieldHtml(t("colName"), '<input class="input" id="an-name" value="' + esc(detail ? detail.notice_name || "" : "") + '">', { required: true }) +
      fieldHtml(t("wmPurOrder"), '<input class="input" id="an-po" value="' + esc(detail ? detail.pur_order_code || "" : "") + '">') +
      fieldHtml(t("colVendor"), '<input class="input" id="an-vendor" value="' + esc(detail ? detail.vendor_name || "" : "") + '">') +
      fieldHtml(t("wmVendorNick"), '<input class="input" id="an-vendornick" value="' + esc(detail ? detail.vendor_nick || "" : "") + '">') +
      fieldHtml(t("wmArrivalDate"), '<input class="input" type="date" id="an-date" value="' + esc(detail && detail.arrival_date ? dateOnly(detail.arrival_date) : todayStr()) + '">') +
      fieldHtml(t("wmContact"), '<input class="input" id="an-contact" value="' + esc(detail ? detail.contact || "" : "") + '">') +
      fieldHtml(t("wmPhone"), '<input class="input" id="an-phone" value="' + esc(detail ? detail.phone || "" : "") + '">') +
      fieldHtml(t("wmFlowId"), '<input class="input input--num" id="an-flow" inputmode="numeric" value="' + esc(detail && detail.select_flow_id ? detail.select_flow_id : 1) + '">') +
      fieldHtml(t("colRemark"), '<input class="input" id="an-remark" value="' + esc(detail ? detail.remark || "" : "") + '">') +
      '</div><div class="field-row field-row--full" style="margin-top:10px"><span class="field-label">' + esc(t("wmLines")) + '</span>' +
      '<div id="an-lines">' + (lines.length ? lines.map(function (l) { return noticeLineRowHtml(opts, l); }).join("") : "") + "</div>" +
      '<button type="button" class="btn btn--sm" id="an-add-line">+ ' + esc(t("wmAddLine")) + "</button></div>" +
      '<p class="modal-error" id="an-error"></p>';
    var modal = root.openModal({
      title: isEdit ? t("wmEditNotice") : t("wmNewNotice"),
      size: "lg",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "an-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#an-error");
            errEl.textContent = "";
            var lineEls = h.body.querySelectorAll(".an-line");
            var payloadLines = [];
            for (var i = 0; i < lineEls.length; i++) {
              var m = lineEls[i].querySelector(".an-line-material").value;
              var q = lineEls[i].querySelector(".an-line-qty").value.trim();
              if (!m) continue;
              if (!q) { errEl.textContent = t("colQuantity") + " / " + t("billRequired"); return; }
              payloadLines.push({ materialId: m, quantityArrival: q, remark: lineEls[i].querySelector(".an-line-remark").value.trim() });
            }
            var payload = {
              noticeCode: h.body.querySelector("#an-code").value.trim(),
              noticeName: h.body.querySelector("#an-name").value.trim(),
              purOrderCode: h.body.querySelector("#an-po").value.trim(),
              vendorName: h.body.querySelector("#an-vendor").value.trim(),
              vendorNick: h.body.querySelector("#an-vendornick").value.trim(),
              arrivalDate: h.body.querySelector("#an-date").value.trim(),
              contact: h.body.querySelector("#an-contact").value.trim(),
              phone: h.body.querySelector("#an-phone").value.trim(),
              selectFlowId: h.body.querySelector("#an-flow").value.trim(),
              remark: h.body.querySelector("#an-remark").value.trim(),
              lines: payloadLines,
            };
            if (!payload.noticeName) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/arrivalnotice", Object.assign({ noticeId: detail.notice_id }, payload));
              else await api("POST", "/api/v1/erp/wm/arrivalnotice", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var addBtn = modal.body.querySelector("#an-add-line");
    if (addBtn) addBtn.addEventListener("click", function () {
      var wrap = modal.body.querySelector("#an-lines");
      var tmp = document.createElement("div");
      tmp.innerHTML = noticeLineRowHtml(opts, {});
      wrap.appendChild(tmp.firstChild);
    });
    modal.body.addEventListener("click", function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("an-line-remove")) {
        var rowEl = e.target.closest(".an-line");
        if (rowEl) rowEl.parentNode.removeChild(rowEl);
      }
    });
  }
  root.registerPage("erp/wm_arrival_notice/index", renderArrivalNotices);

  // ==================== 5/6. 上架规则 & 拣货规则 ====================
  function ruleRenderer(cfg) {
    var state = { page: 1, keyword: "", warehouseId: "" };
    async function render(container) {
      var opts = await fetchOptions();
      var query = "?page=" + state.page + "&pageSize=10&keyword=" + encodeURIComponent(state.keyword) +
        (state.warehouseId ? "&warehouseId=" + encodeURIComponent(state.warehouseId) : "");
      var body = await api("GET", cfg.endpoint + "/list" + query);
      var data = body.data || {};
      var items = Array.isArray(data.items) ? data.items : [];
      var total = Number(data.total) || 0;
      var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
      if (items.length === 0 && total > 0 && state.page > 1) { state.page = 1; return render(container); }
      var reload = function () { return render(container); };
      var rows = items.map(function (r) {
        var actions = "";
        if (can(cfg.perm + ":edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(String(r.rule_id)) + '">' + esc(t("edit")) + "</button>";
        if (can(cfg.perm + ":remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(String(r.rule_id)) + '">' + esc(t("delete")) + "</button>";
        return (
          "<tr>" +
          '<td class="mono">' + esc(r.rule_code || "—") + "</td>" +
          "<td>" + esc(r.rule_name || "—") + "</td>" +
          "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
          "<td>" + esc(r.category_name || "—") + "</td>" +
          '<td><span class="tag tag--info">' + esc(r.strategy_type || "—") + "</span></td>" +
          '<td class="num">' + esc(r.priority === null || r.priority === undefined ? "—" : r.priority) + "</td>" +
          "<td>" + flagTag(Number(r.status) === 0 ? 1 : 0) + "</td>" +
          '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
        );
      }).join("");
      var head = "";
      if (can(cfg.perm + ":add")) head += '<button type="button" class="btn btn--primary" id="rl-new-btn">' + esc(t(cfg.newKey)) + "</button>";
      if (cfg.recommend) head += '<button type="button" class="btn" id="rl-rec-btn">' + esc(t("wmRecommend")) + "</button>";
      if (can(cfg.perm + ":export")) head += '<button type="button" class="btn" id="rl-export-btn">' + esc(t("wmExport")) + "</button>";
      container.innerHTML =
        pageHead(t(cfg.titleKey), t(cfg.descKey), head) +
        '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
        '<input class="input input--search" id="rl-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(state.keyword) + '">' +
        '<select class="select" id="rl-wh-filter">' + optionsHtml(whOptions(opts, true), state.warehouseId) + "</select>" +
        '<button type="button" class="btn" id="rl-search-btn">' + esc(t("search")) + "</button>" +
        '<button type="button" class="btn" id="rl-reset-btn">' + esc(t("reset")) + "</button>" +
        '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
        '<div class="table-wrap"><table><thead><tr>' +
        "<th>" + esc(t("colCode")) + "</th><th>" + esc(t("colName")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("wmCategory")) + "</th>" +
        "<th>" + esc(t("colStrategy")) + "</th><th>" + esc(t("colPriority")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
        (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
        pagerHtml("rl", state.page, pages, total) + "</section>";
      var newBtn = container.querySelector("#rl-new-btn");
      if (newBtn) newBtn.addEventListener("click", function () { openEditor(opts, null, reload); });
      var recBtn = container.querySelector("#rl-rec-btn");
      if (recBtn) recBtn.addEventListener("click", function () { openRecommend(opts); });
      var expBtn = container.querySelector("#rl-export-btn");
      if (expBtn) expBtn.addEventListener("click", async function () {
        try { await downloadXlsx(cfg.endpoint + "/export?keyword=" + encodeURIComponent(state.keyword) + (state.warehouseId ? "&warehouseId=" + encodeURIComponent(state.warehouseId) : ""), cfg.exportName); root.toast(t("savedOk"), "success"); }
        catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
      container.querySelector("#rl-wh-filter").addEventListener("change", function (e) { state.warehouseId = e.target.value; state.page = 1; reload(); });
      bindSearch(container, "rl", state, reload, function (s) { s.warehouseId = ""; });
      bindPager(container, "rl", state, pages, reload);
      var byId = {};
      items.forEach(function (r) { byId[String(r.rule_id)] = r; });
      Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
        button.addEventListener("click", async function () {
          var id = button.getAttribute("data-id");
          var act = button.getAttribute("data-act");
          try {
            if (act === "edit") { openEditor(opts, byId[id], reload); return; }
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", cfg.endpoint + "/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
          } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
        });
      });
    }

    async function openEditor(opts, row, onDone) {
      var isEdit = !!row;
      root.openModal({
        title: isEdit ? t(cfg.editKey) : t(cfg.newKey),
        size: "lg",
        body:
          '<div class="form-grid">' +
          fieldHtml(t("colCode"), '<input class="input" id="rl-code" placeholder="' + esc(t("wmAutoCode")) + '" value="' + esc(row ? row.rule_code || "" : "") + '">') +
          fieldHtml(t("colName"), '<input class="input" id="rl-name" value="' + esc(row ? row.rule_name || "" : "") + '">', { required: true }) +
          fieldHtml(t("colWarehouse"), selectHtml("rl-wh", whOptions(opts, false), row ? row.warehouse_id : ""), { required: true }) +
          fieldHtml(t("wmCategory"), selectHtml("rl-cat", categoryOptions(opts, true), row ? row.material_category_id : "")) +
          fieldHtml(t("colStrategy"), enumSelect("rl-strategy", cfg.strategies.map(function (s) { return [s, s]; }), row ? row.strategy_type : cfg.strategies[0])) +
          fieldHtml(t("colPriority"), '<input class="input input--num" id="rl-priority" inputmode="numeric" value="' + esc(row ? (row.priority === null || row.priority === undefined ? 10 : row.priority) : 10) + '">') +
          fieldHtml(t("colStatus"), enumSelect("rl-status", [["0", t("wmEnabled")], ["1", t("wmDisabled")]], row ? row.status : "0")) +
          fieldHtml(t("colRemark"), '<input class="input" id="rl-remark" value="' + esc(row ? row.remark || "" : "") + '">', { full: true }) +
          '</div><p class="modal-error" id="rl-error"></p>',
        footer: [
          { label: t("cancel"), onClick: function (h) { h.close(); } },
          {
            label: t("save"), kind: "primary", id: "rl-save",
            onClick: async function (h, btn) {
              var errEl = h.body.querySelector("#rl-error");
              errEl.textContent = "";
              var payload = {
                ruleCode: h.body.querySelector("#rl-code").value.trim(),
                ruleName: h.body.querySelector("#rl-name").value.trim(),
                warehouseId: h.body.querySelector("#rl-wh").value,
                materialCategoryId: h.body.querySelector("#rl-cat").value,
                strategyType: h.body.querySelector("#rl-strategy").value,
                priority: h.body.querySelector("#rl-priority").value.trim(),
                status: h.body.querySelector("#rl-status").value,
                remark: h.body.querySelector("#rl-remark").value.trim(),
              };
              if (!payload.ruleName || !payload.warehouseId) { errEl.textContent = t("billRequired"); return; }
              btn.disabled = true;
              try {
                if (isEdit) await api("PUT", cfg.endpoint, Object.assign({ ruleId: row.rule_id }, payload));
                else await api("POST", cfg.endpoint, payload);
                root.toast(t("savedOk"), "success");
                h.close();
                await onDone();
              } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
            },
          },
        ],
      });
    }

    function openRecommend(opts) {
      root.openModal({
        title: t("wmRecommendTitle"),
        size: "lg",
        body:
          '<div class="form-grid">' +
          fieldHtml(t("colMaterial"), selectHtml("rc-material", materialOptions(opts, false), ""), { required: true }) +
          fieldHtml(t("colWarehouse"), selectHtml("rc-wh", whOptions(opts, false), ""), { required: true }) +
          fieldHtml(t("wmQty"), '<input class="input input--num" id="rc-qty" inputmode="decimal" value="1">', { required: true }) +
          fieldHtml(t("wmBatchId"), '<input class="input input--num" id="rc-batch" inputmode="numeric">') +
          '</div><div id="rc-result" class="detail-grid" style="margin-top:12px"></div><p class="modal-error" id="rc-error"></p>',
        footer: [
          { label: t("close"), onClick: function (h) { h.close(); } },
          {
            label: t("wmRecommend"), kind: "primary", id: "rc-run",
            onClick: async function (h, btn) {
              var errEl = h.body.querySelector("#rc-error");
              errEl.textContent = "";
              var materialId = h.body.querySelector("#rc-material").value;
              var warehouseId = h.body.querySelector("#rc-wh").value;
              var quantity = h.body.querySelector("#rc-qty").value.trim();
              var batchId = h.body.querySelector("#rc-batch").value.trim();
              if (!materialId || !warehouseId || !quantity) { errEl.textContent = t("billRequired"); return; }
              btn.disabled = true;
              try {
                var res = await api("POST", "/api/v1/erp/wm/putaway-rule/recommendation", {
                  materialId: materialId, warehouseId: warehouseId, quantity: quantity, batchId: batchId || null,
                });
                var d = (res && res.data) || {};
                var reasons = Array.isArray(d.missingReasons) ? d.missingReasons.join("；") : "";
                h.body.querySelector("#rc-result").innerHTML =
                  '<div class="detail-item"><span class="detail-label">' + esc(t("colLocation")) + '</span><span class="detail-value mono">' + esc(d.locationCode || "—") + "</span></div>" +
                  '<div class="detail-item"><span class="detail-label">' + esc(t("wmEligible")) + '</span><span class="detail-value">' + (d.eligible ? '<span class="tag tag--ok">' + esc(t("wmYes")) + "</span>" : '<span class="tag tag--danger">' + esc(t("wmNo")) + "</span>") + "</span></div>" +
                  '<div class="detail-item"><span class="detail-label">' + esc(t("wmAvailableQty")) + '</span><span class="detail-value num">' + esc(d.availableQuantity === null || d.availableQuantity === undefined ? "—" : formatQty(d.availableQuantity)) + "</span></div>" +
                  '<div class="detail-item"><span class="detail-label">' + esc(t("wmMissingReasons")) + '</span><span class="detail-value">' + esc(reasons || "—") + "</span></div>";
              } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
            },
          },
        ],
      });
    }
    return render;
  }

  root.registerPage("erp/wm_putaway_rule/index", ruleRenderer({
    endpoint: "/api/v1/erp/wm/putawayrule",
    perm: "wm:putawayRule",
    titleKey: "wmPutawayTitle",
    descKey: "wmPutawayDesc",
    newKey: "wmNewPutaway",
    editKey: "wmEditPutaway",
    strategies: ["NEAREST_EMPTY", "CLASS_BASED", "FIFO_LOCATION"],
    recommend: true,
    exportName: "putaway-rules.xlsx",
  }));

  root.registerPage("erp/wm_picking_rule/index", ruleRenderer({
    endpoint: "/api/v1/erp/wm/pickingrule",
    perm: "wm:pickingRule",
    titleKey: "wmPickingTitle",
    descKey: "wmPickingDesc",
    newKey: "wmNewPicking",
    editKey: "wmEditPicking",
    strategies: ["FIFO", "FEFO"],
    recommend: false,
    exportName: "picking-rules.xlsx",
  }));

  // ==================== 7. 条码管理 /wm/barcode ====================
  var bcState = { page: 1, keyword: "", status: "" };

  async function renderBarcodes(container) {
    var opts = await fetchOptions();
    var query = "?page=" + bcState.page + "&pageSize=10&keyword=" + encodeURIComponent(bcState.keyword) +
      (bcState.status ? "&status=" + encodeURIComponent(bcState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/barcode/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && bcState.page > 1) { bcState.page = 1; return renderBarcodes(container); }
    var reload = function () { return renderBarcodes(container); };
    var matMap = {};
    (opts.materials || []).forEach(function (m) { matMap[String(m.material_id)] = (m.material_code || "") + " " + (m.material_name || ""); });
    var rows = items.map(function (r) {
      var actions = "";
      if (can("wm:barcode:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(String(r.barcode_id)) + '">' + esc(t("edit")) + "</button>";
      if (can("wm:barcode:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(String(r.barcode_id)) + '">' + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.barcode_code || "—") + "</td>" +
        '<td><span class="tag tag--info">' + esc(r.primary_object_type || "—") + "</span></td>" +
        "<td>" + esc(r.material_id ? (matMap[String(r.material_id)] || String(r.material_id)) : "—") + "</td>" +
        '<td class="mono">' + esc(r.batch_code || "—") + "</td>" +
        '<td class="mono">' + esc(r.sn_id === null || r.sn_id === undefined ? "—" : String(r.sn_id)) + "</td>" +
        "<td>" + esc(r.biz_type || "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="mono">' + esc(r.expire_time ? dateOnly(r.expire_time) : "—") + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    var head = "";
    if (can("wm:barcode:add")) head += '<button type="button" class="btn btn--primary" id="bc-new-btn">' + esc(t("wmNewBarcode")) + "</button>";
    if (can("wm:barcode:export")) head += '<button type="button" class="btn" id="bc-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wmBarcodeTitle"), t("wmBarcodeDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="bc-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(bcState.keyword) + '">' +
      '<select class="select" id="bc-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "ACTIVE", label: "ACTIVE" }, { value: "INACTIVE", label: "INACTIVE" }, { value: "EXPIRED", label: "EXPIRED" },
      ], bcState.status) + "</select>" +
      '<button type="button" class="btn" id="bc-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="bc-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("wmBarcodeCode")) + "</th><th>" + esc(t("wmPrimaryObject")) + "</th><th>" + esc(t("colMaterial")) + "</th><th>" + esc(t("colBatchCode")) + "</th>" +
      "<th>" + esc(t("wmSn")) + "</th><th>" + esc(t("colBizType")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colExpireTime")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("bc", bcState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#bc-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openBarcodeEditor(opts, null, reload); });
    var expBtn = container.querySelector("#bc-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/barcode/export?keyword=" + encodeURIComponent(bcState.keyword) + (bcState.status ? "&status=" + encodeURIComponent(bcState.status) : ""), "barcodes.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#bc-status-filter").addEventListener("change", function (e) { bcState.status = e.target.value; bcState.page = 1; reload(); });
    bindSearch(container, "bc", bcState, reload, function (s) { s.status = ""; });
    bindPager(container, "bc", bcState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.barcode_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "edit") { openBarcodeEditor(opts, byId[id], reload); return; }
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/erp/wm/barcode/" + encodeURIComponent(id));
          root.toast(t("deletedOk"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openBarcodeEditor(opts, row, onDone) {
    var isEdit = !!row;
    var dis = isEdit ? " disabled" : "";
    root.openModal({
      title: isEdit ? t("wmEditBarcode") : t("wmNewBarcode"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("wmBarcodeCode"), '<input class="input" id="bc-code" value="' + esc(row ? row.barcode_code || "" : "") + '"' + dis + ">", { required: true }) +
        fieldHtml(t("wmPrimaryObject"), "<select class=\"select\" id=\"bc-primary\"" + dis + ">" + optionsHtml([
          { value: "MATERIAL", label: "MATERIAL" }, { value: "SN", label: "SN" }, { value: "STOCK", label: "STOCK" },
        ], row ? row.primary_object_type || "MATERIAL" : "MATERIAL") + "</select>") +
        fieldHtml(t("colMaterial"), "<select class=\"select\" id=\"bc-material\"" + dis + ">" + optionsHtml(materialOptions(opts, true), row ? row.material_id : "") + "</select>") +
        fieldHtml(t("colBatchCode"), '<input class="input" id="bc-batch" value="' + esc(row ? row.batch_code || "" : "") + '"' + dis + ">") +
        fieldHtml(t("wmSnId"), '<input class="input input--num" id="bc-sn" inputmode="numeric" value="' + esc(row && row.sn_id !== null && row.sn_id !== undefined ? row.sn_id : "") + '"' + dis + ">") +
        fieldHtml(t("colBizType"), '<input class="input" id="bc-biztype" value="' + esc(row ? row.biz_type || "" : "") + '"' + dis + ">") +
        fieldHtml(t("wmBizId"), '<input class="input input--num" id="bc-bizid" inputmode="numeric" value="' + esc(row && row.biz_id !== null && row.biz_id !== undefined ? row.biz_id : "") + '"' + dis + ">") +
        fieldHtml(t("colExpireTime"), '<input class="input" type="date" id="bc-expire" value="' + esc(row && row.expire_time ? dateOnly(row.expire_time) : "") + '">') +
        fieldHtml(t("colStatus"), enumSelect("bc-status", [["ACTIVE", "ACTIVE"], ["INACTIVE", "INACTIVE"], ["EXPIRED", "EXPIRED"]], row ? row.status : "ACTIVE")) +
        fieldHtml(t("colRemark"), '<input class="input" id="bc-remark" value="' + esc(row ? row.remark || "" : "") + '">', { full: true }) +
        '</div><p class="modal-error" id="bc-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "bc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#bc-error");
            errEl.textContent = "";
            var status = h.body.querySelector("#bc-status").value;
            var expire = h.body.querySelector("#bc-expire").value.trim();
            var remark = h.body.querySelector("#bc-remark").value.trim();
            if (!isEdit) {
              var code = h.body.querySelector("#bc-code").value.trim();
              if (!code) { errEl.textContent = t("billRequired"); return; }
              var payload = {
                barcodeCode: code,
                primaryObjectType: h.body.querySelector("#bc-primary").value,
                materialId: h.body.querySelector("#bc-material").value || null,
                batchCode: h.body.querySelector("#bc-batch").value.trim(),
                snId: h.body.querySelector("#bc-sn").value.trim() || null,
                bizType: h.body.querySelector("#bc-biztype").value.trim(),
                bizId: h.body.querySelector("#bc-bizid").value.trim() || null,
                expireTime: expire,
                status: status,
                remark: remark,
              };
              btn.disabled = true;
              try {
                await api("POST", "/api/v1/erp/wm/barcode", payload);
                root.toast(t("savedOk"), "success");
                h.close();
                await onDone();
              } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
              return;
            }
            btn.disabled = true;
            try {
              await api("PUT", "/api/v1/erp/wm/barcode", { barcodeId: row.barcode_id, status: status, expireTime: expire, remark: remark });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }
  root.registerPage("erp/wm_barcode/index", renderBarcodes);

  // ==================== 8. 序列号档案 /wm/sn-archive ====================
  var snState = { page: 1, keyword: "", status: "" };

  async function renderSnArchive(container) {
    var query = "?page=" + snState.page + "&pageSize=10&keyword=" + encodeURIComponent(snState.keyword) +
      (snState.status ? "&status=" + encodeURIComponent(snState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/sn/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && snState.page > 1) { snState.page = 1; return renderSnArchive(container); }
    var reload = function () { return renderSnArchive(container); };
    var rows = items.map(function (r) {
      var actions = '<button type="button" class="btn-link" data-act="label" data-id="' + esc(String(r.sn_id)) + '">' + esc(t("wmLabel")) + "</button>";
      if (r.status === "REGISTERED" && r.source_doc_type === "ERP_MANUAL") {
        if (can("wm:sn:remove")) actions += '<button type="button" class="btn-link" data-act="retire" data-id="' + esc(String(r.sn_id)) + '">' + esc(t("wmSnRetire")) + "</button>";
        if (can("wm:sn:edit")) actions += '<button type="button" class="btn-link" data-act="alias" data-id="' + esc(String(r.sn_id)) + '">' + esc(t("wmSnAlias")) + "</button>";
      }
      if (can("wm:sn:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(String(r.sn_id)) + '">' + esc(t("edit")) + "</button>";
      if (can("wm:sn:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(String(r.sn_id)) + '">' + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.sn_code || "—") + "</td>" +
        "<td>" + esc((r.material_code || "") + " " + (r.material_name || "")) + "</td>" +
        '<td class="mono">' + esc(r.batch_code || "—") + "</td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        '<td class="mono">' + esc(r.location_code || "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="mono">' + esc(r.source_doc_no || "—") + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>"
      );
    }).join("");
    var head = "";
    if (can("wm:sn:add")) head += '<button type="button" class="btn btn--primary" id="sn-reserve-btn">' + esc(t("wmSnReserve")) + "</button>";
    if (can("wm:sn:export")) head += '<button type="button" class="btn" id="sn-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wmSnTitle"), t("wmSnDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="sn-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(snState.keyword) + '">' +
      '<select class="select" id="sn-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "REGISTERED", label: "REGISTERED" }, { value: "RETIRED", label: "RETIRED" },
        { value: "IN_STOCK", label: "IN_STOCK" }, { value: "ISSUED", label: "ISSUED" },
        { value: "RESERVED", label: "RESERVED" }, { value: "REPAIR", label: "REPAIR" }, { value: "SCRAP", label: "SCRAP" },
      ], snState.status) + "</select>" +
      '<button type="button" class="btn" id="sn-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="sn-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("wmSnCode")) + "</th><th>" + esc(t("colMaterial")) + "</th><th>" + esc(t("colBatchCode")) + "</th><th>" + esc(t("colWarehouse")) + "</th>" +
      "<th>" + esc(t("colLocation")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colSourceDoc")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("sn", snState.page, pages, total) + "</section>";
    var reserveBtn = container.querySelector("#sn-reserve-btn");
    if (reserveBtn) reserveBtn.addEventListener("click", function () {
      if (root.wmOpenSnReserve) root.wmOpenSnReserve(reload);
    });
    var expBtn = container.querySelector("#sn-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/sn/export?keyword=" + encodeURIComponent(snState.keyword) + (snState.status ? "&status=" + encodeURIComponent(snState.status) : ""), "serial-numbers.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#sn-status-filter").addEventListener("change", function (e) { snState.status = e.target.value; snState.page = 1; reload(); });
    bindSearch(container, "sn", snState, reload, function (s) { s.status = ""; });
    bindPager(container, "sn", snState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.sn_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[id];
        try {
          if (act === "retire") { if (root.wmOpenSnRetire) root.wmOpenSnRetire(row, reload); return; }
          if (act === "alias") { if (root.wmOpenSnAlias) root.wmOpenSnAlias(row, reload); return; }
          if (act === "label") {
            var res = await api("GET", "/api/v1/erp/wm/sn/" + encodeURIComponent(id) + "/label?layout=QR");
            var d = (res && res.data) || {};
            root.openModal({
              title: t("wmLabelTitle"),
              body: '<div class="detail-grid">' +
                '<div class="detail-item"><span class="detail-label">' + esc(t("wmSnCode")) + '</span><span class="detail-value mono">' + esc(d.code || "—") + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("wmSnCode")) + " (" + esc(t("wmScanValue")) + ')</span><span class="detail-value mono">' + esc(d.scanValue || "—") + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("colMaterialCode")) + '</span><span class="detail-value mono">' + esc(d.materialCode || "—") + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("colMaterialName")) + '</span><span class="detail-value">' + esc(d.materialName || "—") + "</span></div>" +
                "</div>",
              footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
            });
            return;
          }
          if (act === "edit") {
            root.openModal({
              title: t("wmEditSnRemark"),
              body: '<label class="field-row field-row--full"><span class="field-label">' + esc(t("colRemark")) + '</span><input class="input" id="sne-remark" value="' + esc(row ? row.remark || "" : "") + '"></label><p class="modal-error" id="sne-error"></p>',
              footer: [
                { label: t("cancel"), onClick: function (h) { h.close(); } },
                {
                  label: t("save"), kind: "primary", id: "sne-save",
                  onClick: async function (h, btn) {
                    var errEl = h.body.querySelector("#sne-error");
                    errEl.textContent = "";
                    btn.disabled = true;
                    try {
                      await api("PUT", "/api/v1/erp/wm/sn", { snId: row.sn_id, remark: h.body.querySelector("#sne-remark").value.trim() });
                      root.toast(t("savedOk"), "success");
                      h.close();
                      await reload();
                    } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
                  },
                },
              ],
            });
            return;
          }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/sn/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/wm_sn_archive/index", renderSnArchive);

  // ==================== 9. 库存报表 /wm/report ====================
  async function renderInventoryReport(container) {
    var opts = await fetchOptions();
    container.innerHTML =
      pageHead(t("wmReportTitle"), t("wmReportDesc"), '<button type="button" class="btn" id="rp-refresh-btn">' + esc(t("wmRefresh")) + "</button>") +
      '<section class="panel" style="margin-bottom:14px"><div class="toolbar"><div class="toolbar-group">' +
      '<strong>' + esc(t("wmReportSummary")) + "</strong>" +
      '<select class="select" id="rp-sum-wh">' + optionsHtml(whOptions(opts, true), "") + "</select>" +
      '<select class="select" id="rp-sum-cat">' + optionsHtml(categoryOptions(opts, true), "") + "</select>" +
      '</div><button type="button" class="btn btn--sm" id="rp-sum-run">' + esc(t("search")) + "</button></div>" +
      '<div class="table-wrap" id="rp-sum-body"></div></section>' +
      '<section class="panel" style="margin-bottom:14px"><div class="toolbar"><div class="toolbar-group">' +
      '<strong>' + esc(t("wmReportAging")) + "</strong>" +
      '<select class="select" id="rp-age-wh">' + optionsHtml(whOptions(opts, true), "") + "</select>" +
      '<input class="input input--num" id="rp-age-days" inputmode="numeric" style="max-width:110px" value="90">' +
      '</div><button type="button" class="btn btn--sm" id="rp-age-run">' + esc(t("search")) + "</button></div>" +
      '<div class="table-wrap" id="rp-age-body"></div></section>' +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<strong>' + esc(t("wmReportTurnover")) + "</strong>" +
      '<select class="select" id="rp-trn-cat">' + optionsHtml(categoryOptions(opts, true), "") + "</select>" +
      '<input class="input input--num" id="rp-trn-months" inputmode="numeric" style="max-width:110px" value="6">' +
      '</div><button type="button" class="btn btn--sm" id="rp-trn-run">' + esc(t("search")) + "</button></div>" +
      '<div class="table-wrap" id="rp-trn-body"></div></section>';

    var loadSummary = async function () {
      var wh = container.querySelector("#rp-sum-wh").value;
      var cat = container.querySelector("#rp-sum-cat").value;
      var parts = [];
      if (wh) parts.push("warehouseId=" + encodeURIComponent(wh));
      if (cat) parts.push("categoryCode=" + encodeURIComponent(cat));
      var q = parts.length ? "?" + parts.join("&") : "";
      var res = await api("GET", "/api/v1/erp/wm/report/summary" + q);
      var list = Array.isArray(res.data) ? res.data : [];
      var rows = list.map(function (r) {
        return "<tr><td>" + esc(r.categoryName || "—") + '</td><td class="num">' + esc(r.materialCount || 0) + '</td><td class="num">' + esc(formatQty(r.totalQty || 0)) + '</td><td class="num">' + esc(formatQty(r.totalAmount || 0)) + "</td></tr>";
      }).join("");
      container.querySelector("#rp-sum-body").innerHTML = '<table><thead><tr><th>' + esc(t("wmCategoryName")) + '</th><th class="num">' + esc(t("wmMaterialCount")) + '</th><th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("colAmount")) + "</th></tr></thead><tbody>" +
        (rows || '<tr><td colspan="4" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table>";
    };
    var loadAging = async function () {
      var wh = container.querySelector("#rp-age-wh").value;
      var days = container.querySelector("#rp-age-days").value.trim();
      var parts = [];
      if (wh) parts.push("warehouseId=" + encodeURIComponent(wh));
      if (days) parts.push("daysThreshold=" + encodeURIComponent(days));
      var q = parts.length ? "?" + parts.join("&") : "";
      var res = await api("GET", "/api/v1/erp/wm/report/aging" + q);
      var list = Array.isArray(res.data) ? res.data : [];
      var rows = list.map(function (r) {
        return "<tr><td>" + esc(r.agingRange || "—") + '</td><td class="num">' + esc(r.skuCount || 0) + '</td><td class="num">' + esc(formatQty(r.totalQty || 0)) + '</td><td class="num">' + esc(formatQty(r.totalAmount || 0)) + "</td></tr>";
      }).join("");
      container.querySelector("#rp-age-body").innerHTML = '<table><thead><tr><th>' + esc(t("wmAgingRange")) + '</th><th class="num">' + esc(t("wmSkuCount")) + '</th><th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("colAmount")) + "</th></tr></thead><tbody>" +
        (rows || '<tr><td colspan="4" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table>";
    };
    var loadTurnover = async function () {
      var cat = container.querySelector("#rp-trn-cat").value;
      var months = container.querySelector("#rp-trn-months").value.trim();
      var parts = [];
      if (cat) parts.push("categoryCode=" + encodeURIComponent(cat));
      if (months) parts.push("months=" + encodeURIComponent(months));
      var q = parts.length ? "?" + parts.join("&") : "";
      var res = await api("GET", "/api/v1/erp/wm/report/turnover" + q);
      var list = Array.isArray(res.data) ? res.data : [];
      var rows = list.map(function (r) {
        return "<tr><td class=\"mono\">" + esc(r.month || "—") + "</td><td>" + esc(r.categoryName || "—") + '</td><td class="num">' + esc(formatQty(r.outQty || 0)) + '</td><td class="num">' + esc(formatQty(r.avgStock || 0)) + '</td><td class="num">' + esc(formatQty(r.turnoverRate || 0)) + "</td></tr>";
      }).join("");
      container.querySelector("#rp-trn-body").innerHTML = '<table><thead><tr><th>' + esc(t("colMonths")) + "</th><th>" + esc(t("wmCategoryName")) + '</th><th class="num">' + esc(t("wmOutQty")) + '</th><th class="num">' + esc(t("wmAvgStock")) + '</th><th class="num">' + esc(t("wmTurnoverRate")) + "</th></tr></thead><tbody>" +
        (rows || '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table>";
    };
    var runAll = async function () {
      try { await Promise.all([loadSummary(), loadAging(), loadTurnover()]); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    };
    container.querySelector("#rp-refresh-btn").addEventListener("click", runAll);
    container.querySelector("#rp-sum-run").addEventListener("click", loadSummary);
    container.querySelector("#rp-age-run").addEventListener("click", loadAging);
    container.querySelector("#rp-trn-run").addEventListener("click", loadTurnover);
    await runAll();
  }
  root.registerPage("erp/wm_report/index", renderInventoryReport);
})();
