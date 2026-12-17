-- 006: 国际化底座（sys_i18n_entry）、菜单种子（六语言）、总账科目/期间种子（来自原版 ry-erp 演示数据）

CREATE TABLE IF NOT EXISTS sys_i18n_entry (
    namespace   VARCHAR(40)  NOT NULL,
    entity_key  VARCHAR(120) NOT NULL,
    locale      VARCHAR(10)  NOT NULL,
    text        VARCHAR(500) NOT NULL,
    PRIMARY KEY (namespace, entity_key, locale)
);

-- ---------------------------------------------------------------------------
-- 菜单（sys_menu）：目录 menu_type='M'，页面 menu_type='C'
-- ---------------------------------------------------------------------------
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
(1,   '工作台',       0,   1, '/index',               'dashboard/index',       NULL, 1, 0, 'C', '0', '0', 'dashboard:index',  'dashboard', 103, 1, now(), 'Dashboard'),
(100, '基础数据',     0,   2, '/bd',                  'Layout',                NULL, 1, 0, 'M', '0', '0', '',                 'material',  103, 1, now(), 'Master data'),
(101, '物料管理',     100, 1, '/bd/material',        'erp/material/index',    NULL, 1, 0, 'C', '0', '0', 'erp:material:list','material',  103, 1, now(), 'Materials'),
(102, '客户管理',     100, 2, '/bd/client',          'generic/bd_client',     NULL, 1, 0, 'C', '0', '0', 'erp:client:list',  'user',      103, 1, now(), 'Customers'),
(103, '供应商管理',   100, 3, '/bd/vendor',          'generic/bd_vendor',     NULL, 1, 0, 'C', '0', '0', 'erp:vendor:list',  'user',      103, 1, now(), 'Suppliers'),
(104, '仓库管理',     100, 4, '/bd/warehouse',       'generic/wm_warehouse',  NULL, 1, 0, 'C', '0', '0', 'erp:warehouse:list','warehouse',103, 1, now(), 'Warehouses'),
(200, '销售管理',     0,   3, '/so',                  'Layout',                NULL, 1, 0, 'M', '0', '0', '',                 'order',     103, 1, now(), 'Sales'),
(201, '销售订单',     200, 1, '/so/orderheader',     'erp/order/index',       NULL, 1, 0, 'C', '0', '0', 'erp:so:list',      'order',     103, 1, now(), 'Sales orders'),
(202, '销售出库',     200, 2, '/wm/sales_issue',     'generic/wm_sales_issue',NULL, 1, 0, 'C', '0', '0', 'erp:issue:list',   'order',     103, 1, now(), 'Sales shipments'),
(203, '库存台账',     200, 3, '/wm/material_stock',  'generic/wm_material_stock', NULL, 1, 0, 'C', '0', '0', 'erp:stock:list',   'material',  103, 1, now(), 'Inventory ledger'),
(300, '财务中心',     0,   4, '/fin',                 'Layout',                NULL, 1, 0, 'M', '0', '0', '',                 'finance',   103, 1, now(), 'Finance'),
(301, '会计科目',     300, 1, '/fin/accounts',       'fin/accounts',          NULL, 1, 0, 'C', '0', '0', 'fin:account:list', 'finance',   103, 1, now(), 'Chart of accounts'),
(302, '记账凭证',     300, 2, '/fin/vouchers',       'fin/vouchers',          NULL, 1, 0, 'C', '0', '0', 'fin:voucher:list', 'finance',   103, 1, now(), 'Vouchers'),
(303, '收款单',       300, 3, '/fin/receipts',       'fin/receipts',          NULL, 1, 0, 'C', '0', '0', 'fin:receipt:list', 'finance',   103, 1, now(), 'Receipts'),
(304, '试算平衡',     300, 4, '/fin/trial-balance',  'fin/trial-balance',     NULL, 1, 0, 'C', '0', '0', 'fin:report:trial', 'finance',   103, 1, now(), 'Trial balance'),
(305, '资产负债表',   300, 5, '/fin/balance-sheet',  'fin/balance-sheet',     NULL, 1, 0, 'C', '0', '0', 'fin:report:bs',    'finance',   103, 1, now(), 'Balance sheet'),
(306, '利润表',       300, 6, '/fin/income-statement','fin/income-statement',  NULL, 1, 0, 'C', '0', '0', 'fin:report:is',    'finance',   103, 1, now(), 'Income statement'),
(400, '系统工具',     0,   5, '/system',              'Layout',                NULL, 1, 0, 'M', '0', '0', '',                 'system',    103, 1, now(), 'System tools'),
(401, '数据表浏览器', 400, 1, '/system/tables',       'system/tables',         NULL, 1, 0, 'C', '0', '0', 'system:table:list','system',    103, 1, now(), 'Data table browser'),
(402, '系统管理',     400, 2, '/system/info',         'system/index',          NULL, 1, 0, 'C', '0', '0', 'system:info:view', 'system',    103, 1, now(), 'System info')
ON CONFLICT (menu_id) DO NOTHING;

-- 菜单名称六语言
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
('menu','1','zh-CN','工作台'),('menu','1','en-US','Dashboard'),('menu','1','pt-BR','Painel'),('menu','1','fr-FR','Tableau de bord'),('menu','1','ur-PK','ڈیش بورڈ'),('menu','1','bn-BD','ড্যাশবোর্ড'),
('menu','100','zh-CN','基础数据'),('menu','100','en-US','Master Data'),('menu','100','pt-BR','Dados Mestres'),('menu','100','fr-FR','Données de base'),('menu','100','ur-PK','بنیادی ڈیٹا'),('menu','100','bn-BD','মাস্টার ডেটা'),
('menu','101','zh-CN','物料管理'),('menu','101','en-US','Materials'),('menu','101','pt-BR','Materiais'),('menu','101','fr-FR','Articles'),('menu','101','ur-PK','مواد کا انتظام'),('menu','101','bn-BD','উপকরণ ব্যবস্থাপনা'),
('menu','102','zh-CN','客户管理'),('menu','102','en-US','Customers'),('menu','102','pt-BR','Clientes'),('menu','102','fr-FR','Clients'),('menu','102','ur-PK','گاہکوں کا انتظام'),('menu','102','bn-BD','গ্রাহক ব্যবস্থাপনা'),
('menu','103','zh-CN','供应商管理'),('menu','103','en-US','Suppliers'),('menu','103','pt-BR','Fornecedores'),('menu','103','fr-FR','Fournisseurs'),('menu','103','ur-PK','سپلائرز کا انتظام'),('menu','103','bn-BD','সরবরাহকারী ব্যবস্থাপনা'),
('menu','104','zh-CN','仓库管理'),('menu','104','en-US','Warehouses'),('menu','104','pt-BR','Armazéns'),('menu','104','fr-FR','Entrepôts'),('menu','104','ur-PK','گوداموں کا انتظام'),('menu','104','bn-BD','গুদাম ব্যবস্থাপনা'),
('menu','200','zh-CN','销售管理'),('menu','200','en-US','Sales'),('menu','200','pt-BR','Vendas'),('menu','200','fr-FR','Ventes'),('menu','200','ur-PK','فروخت کا انتظام'),('menu','200','bn-BD','বিক্রয় ব্যবস্থাপনা'),
('menu','201','zh-CN','销售订单'),('menu','201','en-US','Sales Orders'),('menu','201','pt-BR','Pedidos de Venda'),('menu','201','fr-FR','Commandes de vente'),('menu','201','ur-PK','فروخت کے آرڈرز'),('menu','201','bn-BD','বিক্রয় অর্ডার'),
('menu','202','zh-CN','销售出库'),('menu','202','en-US','Sales Shipments'),('menu','202','pt-BR','Remessas de Venda'),('menu','202','fr-FR','Expéditions de vente'),('menu','202','ur-PK','فروخت کی ترسیل'),('menu','202','bn-BD','বিক্রয় চালান'),
('menu','203','zh-CN','库存台账'),('menu','203','en-US','Inventory Ledger'),('menu','203','pt-BR','Livro de Estoque'),('menu','203','fr-FR','Registre des stocks'),('menu','203','ur-PK','اسٹاک لیجر'),('menu','203','bn-BD','ইনভেন্টরি খতিয়ান'),
('menu','300','zh-CN','财务中心'),('menu','300','en-US','Finance'),('menu','300','pt-BR','Financeiro'),('menu','300','fr-FR','Finance'),('menu','300','ur-PK','مالیاتی مرکز'),('menu','300','bn-BD','অর্থ ব্যবস্থাপনা'),
('menu','301','zh-CN','会计科目'),('menu','301','en-US','Chart of Accounts'),('menu','301','pt-BR','Plano de Contas'),('menu','301','fr-FR','Plan comptable'),('menu','301','ur-PK','اکاؤنٹس کا چارٹ'),('menu','301','bn-BD','হিসাবের তালিকা'),
('menu','302','zh-CN','记账凭证'),('menu','302','en-US','Vouchers'),('menu','302','pt-BR','Comprovantes Contábeis'),('menu','302','fr-FR','Pièces comptables'),('menu','302','ur-PK','اکاؤنٹنگ واؤچرز'),('menu','302','bn-BD','অ্যাকাউন্টিং ভাউচার'),
('menu','303','zh-CN','收款单'),('menu','303','en-US','Receipts'),('menu','303','pt-BR','Recibos'),('menu','303','fr-FR','Reçus'),('menu','303','ur-PK','وصولی رسیدیں'),('menu','303','bn-BD','আদায় রসিদ'),
('menu','304','zh-CN','试算平衡'),('menu','304','en-US','Trial Balance'),('menu','304','pt-BR','Balancete de Verificação'),('menu','304','fr-FR','Balance générale'),('menu','304','ur-PK','آزمائشی توازن'),('menu','304','bn-BD','ট্রায়াল ব্যালান্স'),
('menu','305','zh-CN','资产负债表'),('menu','305','en-US','Balance Sheet'),('menu','305','pt-BR','Balanço Patrimonial'),('menu','305','fr-FR','Bilan'),('menu','305','ur-PK','بیلنس شیٹ'),('menu','305','bn-BD','ব্যালান্স শিট'),
('menu','306','zh-CN','利润表'),('menu','306','en-US','Income Statement'),('menu','306','pt-BR','Demonstração do Resultado'),('menu','306','fr-FR','Compte de résultat'),('menu','306','ur-PK','آمدنی کا گوشوارہ'),('menu','306','bn-BD','আয় বিবরণী'),
('menu','400','zh-CN','系统工具'),('menu','400','en-US','System Tools'),('menu','400','pt-BR','Ferramentas do Sistema'),('menu','400','fr-FR','Outils système'),('menu','400','ur-PK','سسٹم ٹولز'),('menu','400','bn-BD','সিস্টেম সরঞ্জাম'),
('menu','401','zh-CN','数据表浏览器'),('menu','401','en-US','Data Table Browser'),('menu','401','pt-BR','Navegador de Tabelas'),('menu','401','fr-FR','Explorateur de tables'),('menu','401','ur-PK','ڈیٹا ٹیبل براؤزر'),('menu','401','bn-BD','ডেটা টেবিল ব্রাউজার'),
('menu','402','zh-CN','系统管理'),('menu','402','en-US','System Management'),('menu','402','pt-BR','Administração do Sistema'),('menu','402','fr-FR','Administration système'),('menu','402','ur-PK','سسٹم مینجمنٹ'),('menu','402','bn-BD','সিস্টেম ম্যানেজমেন্ট')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 模块名称（表前缀 -> 模块）
-- ---------------------------------------------------------------------------
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
('module','bd','zh-CN','基础数据'),('module','bd','en-US','Master Data'),('module','bd','pt-BR','Dados Mestres'),('module','bd','fr-FR','Données de base'),('module','bd','ur-PK','بنیادی ڈیٹا'),('module','bd','bn-BD','মাস্টার ডেটা'),
('module','so','zh-CN','销售'),('module','so','en-US','Sales'),('module','so','pt-BR','Vendas'),('module','so','fr-FR','Ventes'),('module','so','ur-PK','فروخت'),('module','so','bn-BD','বিক্রয়'),
('module','wm','zh-CN','仓储'),('module','wm','en-US','Inventory'),('module','wm','pt-BR','Armazém'),('module','wm','fr-FR','Stock'),('module','wm','ur-PK','گودام'),('module','wm','bn-BD','গুদাম'),
('module','pu','zh-CN','采购'),('module','pu','en-US','Purchasing'),('module','pu','pt-BR','Compras'),('module','pu','fr-FR','Achats'),('module','pu','ur-PK','خریداری'),('module','pu','bn-BD','ক্রয়'),
('module','prd','zh-CN','生产'),('module','prd','en-US','Production'),('module','prd','pt-BR','Produção'),('module','prd','fr-FR','Production'),('module','prd','ur-PK','پیداوار'),('module','prd','bn-BD','উৎপাদন'),
('module','sch','zh-CN','排程'),('module','sch','en-US','Scheduling'),('module','sch','pt-BR','Programação'),('module','sch','fr-FR','Ordonnancement'),('module','sch','ur-PK','شیڈولنگ'),('module','sch','bn-BD','সময়সূচি'),
('module','fin','zh-CN','财务'),('module','fin','en-US','Finance'),('module','fin','pt-BR','Financeiro'),('module','fin','fr-FR','Finance'),('module','fin','ur-PK','مالیات'),('module','fin','bn-BD','অর্থ'),
('module','gl','zh-CN','总账'),('module','gl','en-US','General Ledger'),('module','gl','pt-BR','Livro Razão'),('module','gl','fr-FR','Grand livre'),('module','gl','ur-PK','جنرل لیجر'),('module','gl','bn-BD','সাধারণ খতিয়ান'),
('module','fa','zh-CN','固定资产'),('module','fa','en-US','Fixed Assets'),('module','fa','pt-BR','Ativo Imobilizado'),('module','fa','fr-FR','Immobilisations'),('module','fa','ur-PK','مقررہ اثاثے'),('module','fa','bn-BD','স্থায়ী সম্পদ'),
('module','mes','zh-CN','制造执行'),('module','mes','en-US','MES'),('module','mes','pt-BR','MES'),('module','mes','fr-FR','MES'),('module','mes','ur-PK','مینوفیکچرنگ ایگزیکیوشن'),('module','mes','bn-BD','এমইএস'),
('module','iot','zh-CN','物联网'),('module','iot','en-US','IoT'),('module','iot','pt-BR','IoT'),('module','iot','fr-FR','IoT'),('module','iot','ur-PK','آئی او ٹی'),('module','iot','bn-BD','আইওটি'),
('module','ai','zh-CN','人工智能'),('module','ai','en-US','AI'),('module','ai','pt-BR','IA'),('module','ai','fr-FR','IA'),('module','ai','ur-PK','اے آئی'),('module','ai','bn-BD','এআই'),
('module','sys','zh-CN','系统'),('module','sys','en-US','System'),('module','sys','pt-BR','Sistema'),('module','sys','fr-FR','Système'),('module','sys','ur-PK','نظام'),('module','sys','bn-BD','সিস্টেম'),
('module','flow','zh-CN','工作流'),('module','flow','en-US','Workflow'),('module','flow','pt-BR','Fluxo de Trabalho'),('module','flow','fr-FR','Flux de travail'),('module','flow','ur-PK','ورک فلو'),('module','flow','bn-BD','কার্যপ্রবাহ'),
('module','act','zh-CN','流程引擎'),('module','act','en-US','Flowable'),('module','act','pt-BR','Flowable'),('module','act','fr-FR','Flowable'),('module','act','ur-PK','فلو ایبل'),('module','act','bn-BD','ফ্লোয়েবল'),
('module','qrtz','zh-CN','定时任务'),('module','qrtz','en-US','Scheduled Jobs'),('module','qrtz','pt-BR','Tarefas Agendadas'),('module','qrtz','fr-FR','Tâches planifiées'),('module','qrtz','ur-PK','شیڈولڈ ٹاسکس'),('module','qrtz','bn-BD','নির্ধারিত কাজ'),
('module','gen','zh-CN','代码生成'),('module','gen','en-US','Code Generation'),('module','gen','pt-BR','Geração de Código'),('module','gen','fr-FR','Génération de code'),('module','gen','ur-PK','کوڈ جنریشن'),('module','gen','bn-BD','কোড জেনারেশন'),
('module','im','zh-CN','即时通讯'),('module','im','en-US','Messaging'),('module','im','pt-BR','Mensagens'),('module','im','fr-FR','Messagerie'),('module','im','ur-PK','میسجنگ'),('module','im','bn-BD','মেসেজিং'),
('module','pay','zh-CN','支付'),('module','pay','en-US','Payments'),('module','pay','pt-BR','Pagamentos'),('module','pay','fr-FR','Paiements'),('module','pay','ur-PK','ادائیگیاں'),('module','pay','bn-BD','পেমেন্ট'),
('module','report','zh-CN','报表'),('module','report','en-US','Reports'),('module','report','pt-BR','Relatórios'),('module','report','fr-FR','Rapports'),('module','report','ur-PK','رپورٹس'),('module','report','bn-BD','রিপোর্ট'),
('module','other','zh-CN','其他'),('module','other','en-US','Other'),('module','other','pt-BR','Outros'),('module','other','fr-FR','Autres'),('module','other','ur-PK','دیگر'),('module','other','bn-BD','অন্যান্য')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 常用表名（未列出的表回退显示表名本身）
-- ---------------------------------------------------------------------------
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
('table','bd_material','zh-CN','物料'),('table','bd_material','en-US','Materials'),('table','bd_material','pt-BR','Materiais'),('table','bd_material','fr-FR','Articles'),('table','bd_material','ur-PK','مواد'),('table','bd_material','bn-BD','উপকরণ'),
('table','bd_client','zh-CN','客户'),('table','bd_client','en-US','Customers'),('table','bd_client','pt-BR','Clientes'),('table','bd_client','fr-FR','Clients'),('table','bd_client','ur-PK','گاہک'),('table','bd_client','bn-BD','গ্রাহক'),
('table','bd_vendor','zh-CN','供应商'),('table','bd_vendor','en-US','Suppliers'),('table','bd_vendor','pt-BR','Fornecedores'),('table','bd_vendor','fr-FR','Fournisseurs'),('table','bd_vendor','ur-PK','سپلائرز'),('table','bd_vendor','bn-BD','সরবরাহকারী'),
('table','wm_warehouse','zh-CN','仓库'),('table','wm_warehouse','en-US','Warehouses'),('table','wm_warehouse','pt-BR','Armazéns'),('table','wm_warehouse','fr-FR','Entrepôts'),('table','wm_warehouse','ur-PK','گودام'),('table','wm_warehouse','bn-BD','গুদাম'),
('table','so_sales_order_header','zh-CN','销售订单'),('table','so_sales_order_header','en-US','Sales Orders'),('table','so_sales_order_header','pt-BR','Pedidos de Venda'),('table','so_sales_order_header','fr-FR','Commandes de vente'),('table','so_sales_order_header','ur-PK','فروخت کے آرڈرز'),('table','so_sales_order_header','bn-BD','বিক্রয় অর্ডার'),
('table','so_sales_order_line','zh-CN','销售订单行'),('table','so_sales_order_line','en-US','Sales Order Lines'),('table','so_sales_order_line','pt-BR','Itens do Pedido de Venda'),('table','so_sales_order_line','fr-FR','Lignes de commande de vente'),('table','so_sales_order_line','ur-PK','فروخت آرڈر کی سطریں'),('table','so_sales_order_line','bn-BD','বিক্রয় অর্ডার লাইন'),
('table','so_invoice','zh-CN','销售发票'),('table','so_invoice','en-US','Sales Invoices'),('table','so_invoice','pt-BR','Notas Fiscais de Venda'),('table','so_invoice','fr-FR','Factures de vente'),('table','so_invoice','ur-PK','فروخت کے انوائس'),('table','so_invoice','bn-BD','বিক্রয় ইনভয়েস'),
('table','wm_sales_issue','zh-CN','销售出库单'),('table','wm_sales_issue','en-US','Sales Shipments'),('table','wm_sales_issue','pt-BR','Remessas de Venda'),('table','wm_sales_issue','fr-FR','Expéditions de vente'),('table','wm_sales_issue','ur-PK','فروخت کی ترسیل'),('table','wm_sales_issue','bn-BD','বিক্রয় চালান'),
('table','wm_material_stock','zh-CN','库存台账'),('table','wm_material_stock','en-US','Inventory Ledger'),('table','wm_material_stock','pt-BR','Livro de Estoque'),('table','wm_material_stock','fr-FR','Registre des stocks'),('table','wm_material_stock','ur-PK','اسٹاک لیجر'),('table','wm_material_stock','bn-BD','ইনভেন্টরি খতিয়ান'),
('table','wm_material_stock_tx','zh-CN','库存流水'),('table','wm_material_stock_tx','en-US','Stock Transactions'),('table','wm_material_stock_tx','pt-BR','Movimentações de Estoque'),('table','wm_material_stock_tx','fr-FR','Mouvements de stock'),('table','wm_material_stock_tx','ur-PK','اسٹاک لین دین'),('table','wm_material_stock_tx','bn-BD','স্টক লেনদেন'),
('table','gl_account','zh-CN','会计科目'),('table','gl_account','en-US','Chart of Accounts'),('table','gl_account','pt-BR','Plano de Contas'),('table','gl_account','fr-FR','Plan comptable'),('table','gl_account','ur-PK','اکاؤنٹس کا چارٹ'),('table','gl_account','bn-BD','হিসাবের তালিকা'),
('table','gl_voucher','zh-CN','记账凭证'),('table','gl_voucher','en-US','Vouchers'),('table','gl_voucher','pt-BR','Comprovantes Contábeis'),('table','gl_voucher','fr-FR','Pièces comptables'),('table','gl_voucher','ur-PK','واؤچرز'),('table','gl_voucher','bn-BD','ভাউচার'),
('table','gl_voucher_line','zh-CN','凭证分录'),('table','gl_voucher_line','en-US','Voucher Lines'),('table','gl_voucher_line','pt-BR','Linhas do Comprovante'),('table','gl_voucher_line','fr-FR','Lignes de pièce'),('table','gl_voucher_line','ur-PK','واؤچر اندراجات'),('table','gl_voucher_line','bn-BD','ভাউচার লাইন'),
('table','gl_period','zh-CN','会计期间'),('table','gl_period','en-US','Accounting Periods'),('table','gl_period','pt-BR','Períodos Contábeis'),('table','gl_period','fr-FR','Périodes comptables'),('table','gl_period','ur-PK','اکاؤنٹنگ ادوار'),('table','gl_period','bn-BD','হিসাবকাল'),
('table','gl_account_balance','zh-CN','科目余额'),('table','gl_account_balance','en-US','Account Balances'),('table','gl_account_balance','pt-BR','Saldos das Contas'),('table','gl_account_balance','fr-FR','Soldes des comptes'),('table','gl_account_balance','ur-PK','اکاؤنٹ بیلنس'),('table','gl_account_balance','bn-BD','হিসাবের স্থিতি'),
('table','fin_receipt','zh-CN','收款单'),('table','fin_receipt','en-US','Receipts'),('table','fin_receipt','pt-BR','Recibos'),('table','fin_receipt','fr-FR','Reçus'),('table','fin_receipt','ur-PK','رسیدیں'),('table','fin_receipt','bn-BD','রসিদ'),
('table','fin_settlement','zh-CN','核销记录'),('table','fin_settlement','en-US','Settlements'),('table','fin_settlement','pt-BR','Liquidações'),('table','fin_settlement','fr-FR','Lettrages'),('table','fin_settlement','ur-PK','تصفیہ ریکارڈ'),('table','fin_settlement','bn-BD','নিষ্পত্তি'),
('table','bd_material_category','zh-CN','物料分类'),('table','bd_material_category','en-US','Material Categories'),('table','bd_material_category','pt-BR','Categorias de Materiais'),('table','bd_material_category','fr-FR','Catégories d''articles'),('table','bd_material_category','ur-PK','مواد کی اقسام'),('table','bd_material_category','bn-BD','উপকরণ শ্রেণি'),
('table','bd_unit_of_measure','zh-CN','计量单位'),('table','bd_unit_of_measure','en-US','Units of Measure'),('table','bd_unit_of_measure','pt-BR','Unidades de Medida'),('table','bd_unit_of_measure','fr-FR','Unités de mesure'),('table','bd_unit_of_measure','ur-PK','پیمائش کی اکائیاں'),('table','bd_unit_of_measure','bn-BD','পরিমাপ একক'),
('table','pu_purchase_order','zh-CN','采购订单'),('table','pu_purchase_order','en-US','Purchase Orders'),('table','pu_purchase_order','pt-BR','Pedidos de Compra'),('table','pu_purchase_order','fr-FR','Commandes d''achat'),('table','pu_purchase_order','ur-PK','خریداری کے آرڈرز'),('table','pu_purchase_order','bn-BD','ক্রয় আদেশ'),
('table','prd_work_order','zh-CN','生产工单'),('table','prd_work_order','en-US','Work Orders'),('table','prd_work_order','pt-BR','Ordens de Produção'),('table','prd_work_order','fr-FR','Ordres de fabrication'),('table','prd_work_order','ur-PK','پروڈکشن ورک آرڈر'),('table','prd_work_order','bn-BD','উৎপাদন কার্যাদেশ'),
('table','sys_user','zh-CN','用户'),('table','sys_user','en-US','Users'),('table','sys_user','pt-BR','Usuários'),('table','sys_user','fr-FR','Utilisateurs'),('table','sys_user','ur-PK','صارفین'),('table','sys_user','bn-BD','ব্যবহারকারী'),
('table','sys_menu','zh-CN','菜单'),('table','sys_menu','en-US','Menus'),('table','sys_menu','pt-BR','Menus'),('table','sys_menu','fr-FR','Menus'),('table','sys_menu','ur-PK','مینو'),('table','sys_menu','bn-BD','মেনু'),
('table','sys_i18n_entry','zh-CN','多语言词条'),('table','sys_i18n_entry','en-US','Translations'),('table','sys_i18n_entry','pt-BR','Traduções'),('table','sys_i18n_entry','fr-FR','Traductions'),('table','sys_i18n_entry','ur-PK','ترجمے'),('table','sys_i18n_entry','bn-BD','অনুবাদ')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 常用列名（未列出的列回退显示列名本身）
-- ---------------------------------------------------------------------------
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
('column','material_code','zh-CN','物料编码'),('column','material_code','en-US','Material Code'),('column','material_code','pt-BR','Código do Material'),('column','material_code','fr-FR','Code article'),('column','material_code','ur-PK','مواد کوڈ'),('column','material_code','bn-BD','উপকরণ কোড'),
('column','material_name','zh-CN','物料名称'),('column','material_name','en-US','Material Name'),('column','material_name','pt-BR','Nome do Material'),('column','material_name','fr-FR','Nom du matériel'),('column','material_name','ur-PK','مواد کا نام'),('column','material_name','bn-BD','উপকরণের নাম'),
('column','material_spec','zh-CN','规格'),('column','material_spec','en-US','Specification'),('column','material_spec','pt-BR','Especificação'),('column','material_spec','fr-FR','Spécification'),('column','material_spec','ur-PK','تفصیلات'),('column','material_spec','bn-BD','স্পেসিফিকেশন'),
('column','status','zh-CN','状态'),('column','status','en-US','Status'),('column','status','pt-BR','Status'),('column','status','fr-FR','Statut'),('column','status','ur-PK','حیثیت'),('column','status','bn-BD','অবস্থা'),
('column','remark','zh-CN','备注'),('column','remark','en-US','Remark'),('column','remark','pt-BR','Observação'),('column','remark','fr-FR','Remarque'),('column','remark','ur-PK','ریمارکس'),('column','remark','bn-BD','মন্তব্য'),
('column','create_time','zh-CN','创建时间'),('column','create_time','en-US','Created At'),('column','create_time','pt-BR','Criado em'),('column','create_time','fr-FR','Créé le'),('column','create_time','ur-PK','تخلیق کا وقت'),('column','create_time','bn-BD','তৈরি সময়'),
('column','update_time','zh-CN','更新时间'),('column','update_time','en-US','Updated At'),('column','update_time','pt-BR','Atualizado em'),('column','update_time','fr-FR','Mis à jour le'),('column','update_time','ur-PK','ترمیم کا وقت'),('column','update_time','bn-BD','আপডেট সময়'),
('column','client_code','zh-CN','客户编码'),('column','client_code','en-US','Customer Code'),('column','client_code','pt-BR','Código do Cliente'),('column','client_code','fr-FR','Code client'),('column','client_code','ur-PK','گاہک کوڈ'),('column','client_code','bn-BD','গ্রাহক কোড'),
('column','client_name','zh-CN','客户名称'),('column','client_name','en-US','Customer Name'),('column','client_name','pt-BR','Nome do Cliente'),('column','client_name','fr-FR','Nom du client'),('column','client_name','ur-PK','گاہک کا نام'),('column','client_name','bn-BD','গ্রাহকের নাম'),
('column','vendor_code','zh-CN','供应商编码'),('column','vendor_code','en-US','Supplier Code'),('column','vendor_code','pt-BR','Código do Fornecedor'),('column','vendor_code','fr-FR','Code fournisseur'),('column','vendor_code','ur-PK','سپلائر کوڈ'),('column','vendor_code','bn-BD','সরবরাহকারী কোড'),
('column','vendor_name','zh-CN','供应商名称'),('column','vendor_name','en-US','Supplier Name'),('column','vendor_name','pt-BR','Nome do Fornecedor'),('column','vendor_name','fr-FR','Nom du fournisseur'),('column','vendor_name','ur-PK','سپلائر کا نام'),('column','vendor_name','bn-BD','সরবরাহকারীর নাম'),
('column','warehouse_code','zh-CN','仓库编码'),('column','warehouse_code','en-US','Warehouse Code'),('column','warehouse_code','pt-BR','Código do Armazém'),('column','warehouse_code','fr-FR','Code entrepôt'),('column','warehouse_code','ur-PK','گودام کوڈ'),('column','warehouse_code','bn-BD','গুদাম কোড'),
('column','warehouse_name','zh-CN','仓库名称'),('column','warehouse_name','en-US','Warehouse Name'),('column','warehouse_name','pt-BR','Nome do Armazém'),('column','warehouse_name','fr-FR','Nom de l''entrepôt'),('column','warehouse_name','ur-PK','گودام کا نام'),('column','warehouse_name','bn-BD','গুদামের নাম'),
('column','so_no','zh-CN','订单号'),('column','so_no','en-US','Order No.'),('column','so_no','pt-BR','Nº do Pedido'),('column','so_no','fr-FR','N° de commande'),('column','so_no','ur-PK','آرڈر نمبر'),('column','so_no','bn-BD','অর্ডার নম্বর'),
('column','order_status','zh-CN','订单状态'),('column','order_status','en-US','Order Status'),('column','order_status','pt-BR','Status do Pedido'),('column','order_status','fr-FR','Statut de la commande'),('column','order_status','ur-PK','آرڈر کی حیثیت'),('column','order_status','bn-BD','অর্ডারের অবস্থা'),
('column','total_amount','zh-CN','总金额'),('column','total_amount','en-US','Total Amount'),('column','total_amount','pt-BR','Valor Total'),('column','total_amount','fr-FR','Montant total'),('column','total_amount','ur-PK','کل رقم'),('column','total_amount','bn-BD','মোট পরিমাণ'),
('column','account_code','zh-CN','科目编码'),('column','account_code','en-US','Account Code'),('column','account_code','pt-BR','Código da Conta'),('column','account_code','fr-FR','Code compte'),('column','account_code','ur-PK','اکاؤنٹ کوڈ'),('column','account_code','bn-BD','হিসাব কোড'),
('column','account_name','zh-CN','科目名称'),('column','account_name','en-US','Account Name'),('column','account_name','pt-BR','Nome da Conta'),('column','account_name','fr-FR','Nom du compte'),('column','account_name','ur-PK','اکاؤنٹ کا نام'),('column','account_name','bn-BD','হিসাবের নাম'),
('column','voucher_no','zh-CN','凭证号'),('column','voucher_no','en-US','Voucher No.'),('column','voucher_no','pt-BR','Nº do Comprovante'),('column','voucher_no','fr-FR','N° de pièce'),('column','voucher_no','ur-PK','واؤچر نمبر'),('column','voucher_no','bn-BD','ভাউচার নম্বর'),
('column','voucher_date','zh-CN','凭证日期'),('column','voucher_date','en-US','Voucher Date'),('column','voucher_date','pt-BR','Data do Comprovante'),('column','voucher_date','fr-FR','Date de la pièce'),('column','voucher_date','ur-PK','واؤچر کی تاریخ'),('column','voucher_date','bn-BD','ভাউচারের তারিখ'),
('column','receipt_no','zh-CN','收款单号'),('column','receipt_no','en-US','Receipt No.'),('column','receipt_no','pt-BR','Nº do Recibo'),('column','receipt_no','fr-FR','N° de reçu'),('column','receipt_no','ur-PK','رسید نمبر'),('column','receipt_no','bn-BD','রসিদ নম্বর'),
('column','amount','zh-CN','金额'),('column','amount','en-US','Amount'),('column','amount','pt-BR','Valor'),('column','amount','fr-FR','Montant'),('column','amount','ur-PK','رقم'),('column','amount','bn-BD','পরিমাণ'),
('column','quantity','zh-CN','数量'),('column','quantity','en-US','Quantity'),('column','quantity','pt-BR','Quantidade'),('column','quantity','fr-FR','Quantité'),('column','quantity','ur-PK','مقدار'),('column','quantity','bn-BD','পরিমাণ'),
('column','stock_quantity','zh-CN','库存数量'),('column','stock_quantity','en-US','Stock Qty'),('column','stock_quantity','pt-BR','Quantidade em Estoque'),('column','stock_quantity','fr-FR','Quantité en stock'),('column','stock_quantity','ur-PK','اسٹاک مقدار'),('column','stock_quantity','bn-BD','স্টক পরিমাণ'),
('column','unit_price','zh-CN','单价'),('column','unit_price','en-US','Unit Price'),('column','unit_price','pt-BR','Preço Unitário'),('column','unit_price','fr-FR','Prix unitaire'),('column','unit_price','ur-PK','اکائی قیمت'),('column','unit_price','bn-BD','একক মূল্য'),
('column','debit','zh-CN','借方'),('column','debit','en-US','Debit'),('column','debit','pt-BR','Débito'),('column','debit','fr-FR','Débit'),('column','debit','ur-PK','ڈیبٹ'),('column','debit','bn-BD','ডেবিট'),
('column','credit','zh-CN','贷方'),('column','credit','en-US','Credit'),('column','credit','pt-BR','Crédito'),('column','credit','fr-FR','Crédit'),('column','credit','ur-PK','کریڈٹ'),('column','credit','bn-BD','ক্রেডিট'),
('column','summary','zh-CN','摘要'),('column','summary','en-US','Summary'),('column','summary','pt-BR','Descrição'),('column','summary','fr-FR','Libellé'),('column','summary','ur-PK','خلاصہ'),('column','summary','bn-BD','সারসংক্ষেপ')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 状态/类型字典（前端通过 /api/v1/i18n/entries 拉取）
-- ---------------------------------------------------------------------------
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
('status','order.DRAFT','zh-CN','草稿'),('status','order.DRAFT','en-US','Draft'),('status','order.DRAFT','pt-BR','Rascunho'),('status','order.DRAFT','fr-FR','Brouillon'),('status','order.DRAFT','ur-PK','مسودہ'),('status','order.DRAFT','bn-BD','খসড়া'),
('status','order.CONFIRMED','zh-CN','已确认'),('status','order.CONFIRMED','en-US','Confirmed'),('status','order.CONFIRMED','pt-BR','Confirmado'),('status','order.CONFIRMED','fr-FR','Confirmé'),('status','order.CONFIRMED','ur-PK','تصدیق شدہ'),('status','order.CONFIRMED','bn-BD','নিশ্চিত'),
('status','order.CHECKED_OK','zh-CN','已确认'),('status','order.CHECKED_OK','en-US','Confirmed'),('status','order.CHECKED_OK','pt-BR','Confirmado'),('status','order.CHECKED_OK','fr-FR','Confirmé'),('status','order.CHECKED_OK','ur-PK','تصدیق شدہ'),('status','order.CHECKED_OK','bn-BD','নিশ্চিত'),
('status','order.APPROVED','zh-CN','已审批'),('status','order.APPROVED','en-US','Approved'),('status','order.APPROVED','pt-BR','Aprovado'),('status','order.APPROVED','fr-FR','Approuvé'),('status','order.APPROVED','ur-PK','منظور شدہ'),('status','order.APPROVED','bn-BD','অনুমোদিত'),
('status','order.REJECTED','zh-CN','已驳回'),('status','order.REJECTED','en-US','Rejected'),('status','order.REJECTED','pt-BR','Rejeitado'),('status','order.REJECTED','fr-FR','Rejeté'),('status','order.REJECTED','ur-PK','مسترد'),('status','order.REJECTED','bn-BD','প্রত্যাখ্যাত'),
('status','order.CANCELLED','zh-CN','已取消'),('status','order.CANCELLED','en-US','Cancelled'),('status','order.CANCELLED','pt-BR','Cancelado'),('status','order.CANCELLED','fr-FR','Annulé'),('status','order.CANCELLED','ur-PK','منسوخ'),('status','order.CANCELLED','bn-BD','বাতিল'),
('status','order.CLOSED','zh-CN','已关闭'),('status','order.CLOSED','en-US','Closed'),('status','order.CLOSED','pt-BR','Fechado'),('status','order.CLOSED','fr-FR','Clôturé'),('status','order.CLOSED','ur-PK','بند'),('status','order.CLOSED','bn-BD','বন্ধ'),
('status','voucher.DRAFT','zh-CN','草稿'),('status','voucher.DRAFT','en-US','Draft'),('status','voucher.DRAFT','pt-BR','Rascunho'),('status','voucher.DRAFT','fr-FR','Brouillon'),('status','voucher.DRAFT','ur-PK','مسودہ'),('status','voucher.DRAFT','bn-BD','খসড়া'),
('status','voucher.POSTED','zh-CN','已过账'),('status','voucher.POSTED','en-US','Posted'),('status','voucher.POSTED','pt-BR','Lançado'),('status','voucher.POSTED','fr-FR','Comptabilisé'),('status','voucher.POSTED','ur-PK','پوسٹ شدہ'),('status','voucher.POSTED','bn-BD','পোস্ট করা'),
('status','voucher.CANCELLED','zh-CN','已作废'),('status','voucher.CANCELLED','en-US','Voided'),('status','voucher.CANCELLED','pt-BR','Cancelado'),('status','voucher.CANCELLED','fr-FR','Annulé'),('status','voucher.CANCELLED','ur-PK','منسوخ'),('status','voucher.CANCELLED','bn-BD','বাতিল'),
('status','period.OPEN','zh-CN','开放'),('status','period.OPEN','en-US','Open'),('status','period.OPEN','pt-BR','Aberto'),('status','period.OPEN','fr-FR','Ouverte'),('status','period.OPEN','ur-PK','کھلا'),('status','period.OPEN','bn-BD','খোলা'),
('status','period.CLOSED','zh-CN','已关账'),('status','period.CLOSED','en-US','Closed'),('status','period.CLOSED','pt-BR','Encerrado'),('status','period.CLOSED','fr-FR','Clôturée'),('status','period.CLOSED','ur-PK','بند'),('status','period.CLOSED','bn-BD','বন্ধ'),
('status','receipt.DRAFT','zh-CN','草稿'),('status','receipt.DRAFT','en-US','Draft'),('status','receipt.DRAFT','pt-BR','Rascunho'),('status','receipt.DRAFT','fr-FR','Brouillon'),('status','receipt.DRAFT','ur-PK','مسودہ'),('status','receipt.DRAFT','bn-BD','খসড়া'),
('status','receipt.CONFIRMED','zh-CN','已确认'),('status','receipt.CONFIRMED','en-US','Confirmed'),('status','receipt.CONFIRMED','pt-BR','Confirmado'),('status','receipt.CONFIRMED','fr-FR','Confirmé'),('status','receipt.CONFIRMED','ur-PK','تصدیق شدہ'),('status','receipt.CONFIRMED','bn-BD','নিশ্চিত'),
('status','receipt.SETTLED','zh-CN','已核销'),('status','receipt.SETTLED','en-US','Settled'),('status','receipt.SETTLED','pt-BR','Liquidado'),('status','receipt.SETTLED','fr-FR','Lettré'),('status','receipt.SETTLED','ur-PK','تصفیہ شدہ'),('status','receipt.SETTLED','bn-BD','নিষ্পত্তিকৃত'),
('status','receipt.CANCELLED','zh-CN','已作废'),('status','receipt.CANCELLED','en-US','Voided'),('status','receipt.CANCELLED','pt-BR','Cancelado'),('status','receipt.CANCELLED','fr-FR','Annulé'),('status','receipt.CANCELLED','ur-PK','منسوخ'),('status','receipt.CANCELLED','bn-BD','বাতিল'),
('status','accountType.ASSET','zh-CN','资产'),('status','accountType.ASSET','en-US','Asset'),('status','accountType.ASSET','pt-BR','Ativo'),('status','accountType.ASSET','fr-FR','Actif'),('status','accountType.ASSET','ur-PK','اثاثہ'),('status','accountType.ASSET','bn-BD','সম্পদ'),
('status','accountType.LIABILITY','zh-CN','负债'),('status','accountType.LIABILITY','en-US','Liability'),('status','accountType.LIABILITY','pt-BR','Passivo'),('status','accountType.LIABILITY','fr-FR','Passif'),('status','accountType.LIABILITY','ur-PK','ذمہ داری'),('status','accountType.LIABILITY','bn-BD','দায়'),
('status','accountType.EQUITY','zh-CN','所有者权益'),('status','accountType.EQUITY','en-US','Equity'),('status','accountType.EQUITY','pt-BR','Patrimônio Líquido'),('status','accountType.EQUITY','fr-FR','Capitaux propres'),('status','accountType.EQUITY','ur-PK','ملکیت'),('status','accountType.EQUITY','bn-BD','মালিকানা স্বত্ব'),
('status','accountType.COST','zh-CN','成本'),('status','accountType.COST','en-US','Cost'),('status','accountType.COST','pt-BR','Custo'),('status','accountType.COST','fr-FR','Coût'),('status','accountType.COST','ur-PK','لاگت'),('status','accountType.COST','bn-BD','ব্যয়'),
('status','accountType.INCOME','zh-CN','收入'),('status','accountType.INCOME','en-US','Income'),('status','accountType.INCOME','pt-BR','Receita'),('status','accountType.INCOME','fr-FR','Produit'),('status','accountType.INCOME','ur-PK','آمدنی'),('status','accountType.INCOME','bn-BD','আয়'),
('status','accountType.EXPENSE','zh-CN','费用'),('status','accountType.EXPENSE','en-US','Expense'),('status','accountType.EXPENSE','pt-BR','Despesa'),('status','accountType.EXPENSE','fr-FR','Charge'),('status','accountType.EXPENSE','ur-PK','خرچ'),('status','accountType.EXPENSE','bn-BD','ব্যয়'),
('status','dir.DEBIT','zh-CN','借方'),('status','dir.DEBIT','en-US','Debit'),('status','dir.DEBIT','pt-BR','Débito'),('status','dir.DEBIT','fr-FR','Débit'),('status','dir.DEBIT','ur-PK','ڈیبٹ'),('status','dir.DEBIT','bn-BD','ডেবিট'),
('status','dir.CREDIT','zh-CN','贷方'),('status','dir.CREDIT','en-US','Credit'),('status','dir.CREDIT','pt-BR','Crédito'),('status','dir.CREDIT','fr-FR','Crédit'),('status','dir.CREDIT','ur-PK','کریڈٹ'),('status','dir.CREDIT','bn-BD','ক্রেডিট'),
('status','source.MANUAL','zh-CN','手工凭证'),('status','source.MANUAL','en-US','Manual'),('status','source.MANUAL','pt-BR','Manual'),('status','source.MANUAL','fr-FR','Manuelle'),('status','source.MANUAL','ur-PK','دستی'),('status','source.MANUAL','bn-BD','ম্যানুয়াল'),
('status','source.SO_INVOICE','zh-CN','销售发票'),('status','source.SO_INVOICE','en-US','Sales Invoice'),('status','source.SO_INVOICE','pt-BR','Nota Fiscal de Venda'),('status','source.SO_INVOICE','fr-FR','Facture de vente'),('status','source.SO_INVOICE','ur-PK','فروخت انوائس'),('status','source.SO_INVOICE','bn-BD','বিক্রয় ইনভয়েস'),
('status','source.PU_INVOICE','zh-CN','采购发票'),('status','source.PU_INVOICE','en-US','Purchase Invoice'),('status','source.PU_INVOICE','pt-BR','Nota Fiscal de Compra'),('status','source.PU_INVOICE','fr-FR','Facture d''achat'),('status','source.PU_INVOICE','ur-PK','خریداری انوائس'),('status','source.PU_INVOICE','bn-BD','ক্রয় ইনভয়েস'),
('status','source.RECEIPT','zh-CN','收款单'),('status','source.RECEIPT','en-US','Receipt'),('status','source.RECEIPT','pt-BR','Recibo'),('status','source.RECEIPT','fr-FR','Reçu'),('status','source.RECEIPT','ur-PK','رسید'),('status','source.RECEIPT','bn-BD','রসিদ'),
('status','receiptType.BANK','zh-CN','银行'),('status','receiptType.BANK','en-US','Bank'),('status','receiptType.BANK','pt-BR','Banco'),('status','receiptType.BANK','fr-FR','Banque'),('status','receiptType.BANK','ur-PK','بینک'),('status','receiptType.BANK','bn-BD','ব্যাংক'),
('status','receiptType.CASH','zh-CN','现金'),('status','receiptType.CASH','en-US','Cash'),('status','receiptType.CASH','pt-BR','Dinheiro'),('status','receiptType.CASH','fr-FR','Espèces'),('status','receiptType.CASH','ur-PK','نقد'),('status','receiptType.CASH','bn-BD','নগদ'),
('status','direction.AR','zh-CN','应收'),('status','direction.AR','en-US','Receivable'),('status','direction.AR','pt-BR','A Receber'),('status','direction.AR','fr-FR','Client'),('status','direction.AR','ur-PK','وصولی'),('status','direction.AR','bn-BD','প্রাপ্য'),
('status','direction.AP','zh-CN','应付'),('status','direction.AP','en-US','Payable'),('status','direction.AP','pt-BR','A Pagar'),('status','direction.AP','fr-FR','Fournisseur'),('status','direction.AP','ur-PK','ادائیگی'),('status','direction.AP','bn-BD','প্রদেয়'),
('status','material.0','zh-CN','正常'),('status','material.0','en-US','Active'),('status','material.0','pt-BR','Ativo'),('status','material.0','fr-FR','Actif'),('status','material.0','ur-PK','فعال'),('status','material.0','bn-BD','সক্রিয়'),
('status','material.1','zh-CN','停用'),('status','material.1','en-US','Inactive'),('status','material.1','pt-BR','Inativo'),('status','material.1','fr-FR','Inactif'),('status','material.1','ur-PK','غیر فعال'),('status','material.1','bn-BD','নিষ্ক্রিয়')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 会计科目种子（来自原版 ry-erp，zh 名称与科目编码保持与原版一致）
-- ---------------------------------------------------------------------------
INSERT INTO gl_account (account_id, tenant_id, account_code, account_name, account_type, balance_dir, parent_id, level_num, is_leaf, is_recon, is_open_item, currency, status, sort_order) VALUES
(6005001,'000000','1001','库存现金','ASSET','DEBIT',0,1,'1','0','0','CNY','0',10),
(6005002,'000000','1002','银行存款','ASSET','DEBIT',0,1,'1','0','0','CNY','0',20),
(6005003,'000000','1122','应收账款','ASSET','DEBIT',0,1,'1','1','1','CNY','0',30),
(6005004,'000000','1123','预付账款','ASSET','DEBIT',0,1,'1','0','0','CNY','0',40),
(6005005,'000000','1221','其他应收款','ASSET','DEBIT',0,1,'1','0','0','CNY','0',50),
(6005006,'000000','1401','材料采购','ASSET','DEBIT',0,1,'0','0','0','CNY','0',60),
(6005007,'000000','1403','原材料','ASSET','DEBIT',0,1,'1','0','0','CNY','0',70),
(6005008,'000000','1405','库存商品','ASSET','DEBIT',0,1,'1','0','0','CNY','0',80),
(6005009,'000000','1601','固定资产','ASSET','DEBIT',0,1,'1','0','0','CNY','0',90),
(6005010,'000000','1602','累计折旧','ASSET','CREDIT',0,1,'1','0','0','CNY','0',100),
(2127998490880512002,'000000','1901','待处理财产损溢','ASSET','DEBIT',0,1,'1','0','0','CNY','0',110),
(6005020,'000000','2202','应付账款','LIABILITY','CREDIT',0,1,'1','1','1','CNY','0',120),
(6005021,'000000','2203','预收账款','LIABILITY','CREDIT',0,1,'1','0','0','CNY','0',130),
(6005022,'000000','2211','应付职工薪酬','LIABILITY','CREDIT',0,1,'1','0','0','CNY','0',140),
(6005023,'000000','2221','应交税费','LIABILITY','CREDIT',0,1,'0','0','0','CNY','0',150),
(6005024,'000000','2221.01','应交增值税-销项税额','LIABILITY','CREDIT',6005023,2,'1','0','0','CNY','0',151),
(6005025,'000000','2221.02','应交增值税-进项税额','LIABILITY','CREDIT',6005023,2,'1','0','0','CNY','0',152),
(6005030,'000000','4001','实收资本','EQUITY','CREDIT',0,1,'1','0','0','CNY','0',160),
(6005031,'000000','4103','本年利润','EQUITY','CREDIT',0,1,'1','0','0','CNY','0',170),
(6005032,'000000','4104','未分配利润','EQUITY','CREDIT',0,1,'1','0','0','CNY','0',180),
(6005040,'000000','5001','生产成本','COST','DEBIT',0,1,'1','0','0','CNY','0',190),
(6005041,'000000','5101','制造费用','COST','DEBIT',0,1,'1','0','0','CNY','0',200),
(6005050,'000000','6001','主营业务收入','INCOME','CREDIT',0,1,'1','0','0','CNY','0',210),
(6005059,'000000','6301','营业外收入','INCOME','CREDIT',0,1,'1','0','0','CNY','0',220),
(6005051,'000000','6401','主营业务成本','EXPENSE','DEBIT',0,1,'1','0','0','CNY','0',230),
(6005057,'000000','6403','税金及附加','EXPENSE','DEBIT',0,1,'1','0','0','CNY','0',240),
(6005052,'000000','6601','销售费用','EXPENSE','DEBIT',0,1,'1','0','0','CNY','0',250),
(6005053,'000000','6602','管理费用','EXPENSE','DEBIT',0,1,'1','0','0','CNY','0',260),
(6005054,'000000','6603','财务费用','EXPENSE','DEBIT',0,1,'0','0','0','CNY','0',270),
(6005055,'000000','6603.01','财务费用-利息收入','EXPENSE','DEBIT',6005054,2,'1','0','0','CNY','0',271),
(6005056,'000000','6603.02','财务费用-汇兑损益','EXPENSE','DEBIT',6005054,2,'1','0','0','CNY','0',272),
(6005058,'000000','6711','营业外支出','EXPENSE','DEBIT',0,1,'1','0','0','CNY','0',280)
ON CONFLICT (account_id) DO NOTHING;

-- 科目名称六语言（按科目编码；zh-CN 也入库以便统一查询）
INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
('account','1001','zh-CN','库存现金'),('account','1001','en-US','Cash on Hand'),('account','1001','pt-BR','Caixa'),('account','1001','fr-FR','Caisse'),('account','1001','ur-PK','نقدی'),('account','1001','bn-BD','নগদ'),
('account','1002','zh-CN','银行存款'),('account','1002','en-US','Bank Deposits'),('account','1002','pt-BR','Bancos'),('account','1002','fr-FR','Banques'),('account','1002','ur-PK','بینک'),('account','1002','bn-BD','ব্যাংক জমা'),
('account','1122','zh-CN','应收账款'),('account','1122','en-US','Accounts Receivable'),('account','1122','pt-BR','Contas a Receber'),('account','1122','fr-FR','Créances clients'),('account','1122','ur-PK','وصولی حسابات'),('account','1122','bn-BD','প্রাপ্য হিসাব'),
('account','1123','zh-CN','预付账款'),('account','1123','en-US','Prepayments'),('account','1123','pt-BR','Adiantamentos'),('account','1123','fr-FR','Avances fournisseurs'),('account','1123','ur-PK','پیشگی ادائیگیاں'),('account','1123','bn-BD','অগ্রিম প্রদান'),
('account','1221','zh-CN','其他应收款'),('account','1221','en-US','Other Receivables'),('account','1221','pt-BR','Outros Créditos'),('account','1221','fr-FR','Autres créances'),('account','1221','ur-PK','دیگر وصولیاں'),('account','1221','bn-BD','অন্যান্য প্রাপ্য'),
('account','1401','zh-CN','材料采购'),('account','1401','en-US','Material Purchases'),('account','1401','pt-BR','Compras de Materiais'),('account','1401','fr-FR','Achats de matières'),('account','1401','ur-PK','مواد کی خریداری'),('account','1401','bn-BD','উপকরণ ক্রয়'),
('account','1403','zh-CN','原材料'),('account','1403','en-US','Raw Materials'),('account','1403','pt-BR','Matérias-Primas'),('account','1403','fr-FR','Matières premières'),('account','1403','ur-PK','خام مال'),('account','1403','bn-BD','কাঁচামাল'),
('account','1405','zh-CN','库存商品'),('account','1405','en-US','Finished Goods'),('account','1405','pt-BR','Produtos Acabados'),('account','1405','fr-FR','Produits finis'),('account','1405','ur-PK','تیار شدہ مال'),('account','1405','bn-BD','তৈরি পণ্য'),
('account','1601','zh-CN','固定资产'),('account','1601','en-US','Fixed Assets'),('account','1601','pt-BR','Ativo Imobilizado'),('account','1601','fr-FR','Immobilisations'),('account','1601','ur-PK','مقررہ اثاثے'),('account','1601','bn-BD','স্থায়ী সম্পদ'),
('account','1602','zh-CN','累计折旧'),('account','1602','en-US','Accumulated Depreciation'),('account','1602','pt-BR','Depreciação Acumulada'),('account','1602','fr-FR','Amortissements cumulés'),('account','1602','ur-PK','جمع شدہ فرسودگی'),('account','1602','bn-BD','সঞ্চিত অবচয়'),
('account','1901','zh-CN','待处理财产损溢'),('account','1901','en-US','Pending Property Gains/Losses'),('account','1901','pt-BR','Ganhos/Perdas a Apropriar'),('account','1901','fr-FR','Écarts d''inventaire en attente'),('account','1901','ur-PK','زیر التوا اثاثہ منافع و نقصان'),('account','1901','bn-BD','অমীমাংসিত সম্পত্তি লাভ-ক্ষতি'),
('account','2202','zh-CN','应付账款'),('account','2202','en-US','Accounts Payable'),('account','2202','pt-BR','Contas a Pagar'),('account','2202','fr-FR','Dettes fournisseurs'),('account','2202','ur-PK','قابل ادائیگی حسابات'),('account','2202','bn-BD','প্রদেয় হিসাব'),
('account','2203','zh-CN','预收账款'),('account','2203','en-US','Advances from Customers'),('account','2203','pt-BR','Adiantamentos de Clientes'),('account','2203','fr-FR','Avances clients'),('account','2203','ur-PK','پیشگی وصولیاں'),('account','2203','bn-BD','অগ্রিম আদায়'),
('account','2211','zh-CN','应付职工薪酬'),('account','2211','en-US','Employee Benefits Payable'),('account','2211','pt-BR','Salários a Pagar'),('account','2211','fr-FR','Dettes salariales'),('account','2211','ur-PK','قابل ادائیگی تنخواہیں'),('account','2211','bn-BD','প্রদেয় কর্মচারী বেতন'),
('account','2221','zh-CN','应交税费'),('account','2221','en-US','Taxes Payable'),('account','2221','pt-BR','Impostos a Recolher'),('account','2221','fr-FR','Impôts à payer'),('account','2221','ur-PK','قابل ادائیگی ٹیکس'),('account','2221','bn-BD','প্রদেয় কর'),
('account','2221.01','zh-CN','应交增值税-销项税额'),('account','2221.01','en-US','VAT Payable - Output Tax'),('account','2221.01','pt-BR','IVA a Recolher - Débito'),('account','2221.01','fr-FR','TVA à payer - Collectée'),('account','2221.01','ur-PK','ویٹ - قابل ادائیگی آؤٹ پٹ ٹیکس'),('account','2221.01','bn-BD','ভ্যাট - প্রদেয় আউটপুট কর'),
('account','2221.02','zh-CN','应交增值税-进项税额'),('account','2221.02','en-US','VAT Payable - Input Tax'),('account','2221.02','pt-BR','IVA a Recuperar - Crédito'),('account','2221.02','fr-FR','TVA - Déductible'),('account','2221.02','ur-PK','ویٹ - ان پٹ ٹیکس'),('account','2221.02','bn-BD','ভ্যাট - ইনপুট কর'),
('account','4001','zh-CN','实收资本'),('account','4001','en-US','Paid-in Capital'),('account','4001','pt-BR','Capital Social'),('account','4001','fr-FR','Capital social'),('account','4001','ur-PK','ادا شدہ سرمایہ'),('account','4001','bn-BD','পরিশোধিত মূলধন'),
('account','4103','zh-CN','本年利润'),('account','4103','en-US','Current Year Profit'),('account','4103','pt-BR','Lucro do Exercício'),('account','4103','fr-FR','Bénéfice de l''exercice'),('account','4103','ur-PK','رواں سال کا منافع'),('account','4103','bn-BD','চলতি বছরের মুনাফা'),
('account','4104','zh-CN','未分配利润'),('account','4104','en-US','Retained Earnings'),('account','4104','pt-BR','Lucros Acumulados'),('account','4104','fr-FR','Bénéfices non répartis'),('account','4104','ur-PK','غیر تقسیم شدہ منافع'),('account','4104','bn-BD','সঞ্চিত মুনাফা'),
('account','5001','zh-CN','生产成本'),('account','5001','en-US','Production Cost'),('account','5001','pt-BR','Custos de Produção'),('account','5001','fr-FR','Coûts de production'),('account','5001','ur-PK','پیداواری لاگت'),('account','5001','bn-BD','উৎপাদন ব্যয়'),
('account','5101','zh-CN','制造费用'),('account','5101','en-US','Manufacturing Overhead'),('account','5101','pt-BR','Custos Indiretos de Fabricação'),('account','5101','fr-FR','Frais généraux de fabrication'),('account','5101','ur-PK','تیاری کے اخراجات'),('account','5101','bn-BD','উৎপাদন সাধারণ ব্যয়'),
('account','6001','zh-CN','主营业务收入'),('account','6001','en-US','Main Business Revenue'),('account','6001','pt-BR','Receita Operacional Principal'),('account','6001','fr-FR','Chiffre d''affaires principal'),('account','6001','ur-PK','بنیادی کاروباری آمدنی'),('account','6001','bn-BD','প্রধান ব্যবসায়িক আয়'),
('account','6301','zh-CN','营业外收入'),('account','6301','en-US','Non-operating Income'),('account','6301','pt-BR','Receitas Não Operacionais'),('account','6301','fr-FR','Produits hors exploitation'),('account','6301','ur-PK','غیر کاروباری آمدنی'),('account','6301','bn-BD','অব্যবসায়িক আয়'),
('account','6401','zh-CN','主营业务成本'),('account','6401','en-US','Cost of Goods Sold'),('account','6401','pt-BR','Custo das Mercadorias Vendidas'),('account','6401','fr-FR','Coût des ventes'),('account','6401','ur-PK','بنیادی کاروباری لاگت'),('account','6401','bn-BD','প্রধান ব্যবসায়িক ব্যয়'),
('account','6403','zh-CN','税金及附加'),('account','6403','en-US','Taxes and Surcharges'),('account','6403','pt-BR','Impostos e Taxas'),('account','6403','fr-FR','Impôts et taxes'),('account','6403','ur-PK','ٹیکس اور اضافی محصول'),('account','6403','bn-BD','কর ও সারচার্জ'),
('account','6601','zh-CN','销售费用'),('account','6601','en-US','Selling Expenses'),('account','6601','pt-BR','Despesas de Vendas'),('account','6601','fr-FR','Frais de vente'),('account','6601','ur-PK','فروخت کے اخراجات'),('account','6601','bn-BD','বিক্রয় ব্যয়'),
('account','6602','zh-CN','管理费用'),('account','6602','en-US','Administrative Expenses'),('account','6602','pt-BR','Despesas Administrativas'),('account','6602','fr-FR','Frais administratifs'),('account','6602','ur-PK','انتظامی اخراجات'),('account','6602','bn-BD','প্রশাসনিক ব্যয়'),
('account','6603','zh-CN','财务费用'),('account','6603','en-US','Financial Expenses'),('account','6603','pt-BR','Despesas Financeiras'),('account','6603','fr-FR','Frais financiers'),('account','6603','ur-PK','مالیاتی اخراجات'),('account','6603','bn-BD','আর্থিক ব্যয়'),
('account','6603.01','zh-CN','财务费用-利息收入'),('account','6603.01','en-US','Financial Expenses - Interest Income'),('account','6603.01','pt-BR','Despesas Financeiras - Receitas de Juros'),('account','6603.01','fr-FR','Frais financiers - Produits d''intérêts'),('account','6603.01','ur-PK','مالیاتی اخراجات - سود کی آمدنی'),('account','6603.01','bn-BD','আর্থিক ব্যয় - সুদ আয়'),
('account','6603.02','zh-CN','财务费用-汇兑损益'),('account','6603.02','en-US','Financial Expenses - FX Gains/Losses'),('account','6603.02','pt-BR','Despesas Financeiras - Variação Cambial'),('account','6603.02','fr-FR','Frais financiers - Écarts de change'),('account','6603.02','ur-PK','مالیاتی اخراجات - زر مبادلہ منافع و نقصان'),('account','6603.02','bn-BD','আর্থিক ব্যয় - বৈদেশিক মুদ্রা লাভ-ক্ষতি'),
('account','6711','zh-CN','营业外支出'),('account','6711','en-US','Non-operating Expenses'),('account','6711','pt-BR','Despesas Não Operacionais'),('account','6711','fr-FR','Charges hors exploitation'),('account','6711','ur-PK','غیر کاروباری اخراجات'),('account','6711','bn-BD','অব্যবসায়িক ব্যয়')
ON CONFLICT (namespace, entity_key, locale) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 会计期间种子（2026 年 12 个自然月）
-- ---------------------------------------------------------------------------
INSERT INTO gl_period (period_id, tenant_id, fiscal_year, period_no, period_name, start_date, end_date, status) VALUES
(1,'000000',2026,1,'2026年01期','2026-01-01','2026-01-31','OPEN'),
(2,'000000',2026,2,'2026年02期','2026-02-01','2026-02-28','OPEN'),
(3,'000000',2026,3,'2026年03期','2026-03-01','2026-03-31','OPEN'),
(4,'000000',2026,4,'2026年04期','2026-04-01','2026-04-30','OPEN'),
(5,'000000',2026,5,'2026年05期','2026-05-01','2026-05-31','OPEN'),
(6,'000000',2026,6,'2026年06期','2026-06-01','2026-06-30','OPEN'),
(7,'000000',2026,7,'2026年07期','2026-07-01','2026-07-31','OPEN'),
(8,'000000',2026,8,'2026年08期','2026-08-01','2026-08-31','OPEN'),
(9,'000000',2026,9,'2026年09期','2026-09-01','2026-09-30','OPEN'),
(10,'000000',2026,10,'2026年10期','2026-10-01','2026-10-31','OPEN'),
(11,'000000',2026,11,'2026年11期','2026-11-01','2026-11-30','OPEN'),
(12,'000000',2026,12,'2026年12期','2026-12-01','2026-12-31','OPEN')
ON CONFLICT (period_id) DO NOTHING;
