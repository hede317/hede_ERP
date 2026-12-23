-- 039: Day 54 / Batch IM-PAY-UI —— IM 管理（6 页）+ 支付管理（2 页）真实表页面 + 按钮 + 六语言词条。幂等。
INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1700, 'IM 管理', 0, 86, '/im', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'im'),
  (1701, '消息记录', 1700, 1, '/im/message', 'generic/im_message', NULL, 1, 0, 'C', '0', '0', 'im:table:list', 'system', 103, 1, now(), 'im'),
  (1702, '好友管理', 1700, 2, '/im/friend', 'generic/im_friend', NULL, 1, 0, 'C', '0', '0', 'im:table:list', 'system', 103, 1, now(), 'im'),
  (1703, '群组管理', 1700, 3, '/im/group', 'generic/im_group', NULL, 1, 0, 'C', '0', '0', 'im:table:list', 'system', 103, 1, now(), 'im'),
  (1704, '群成员', 1700, 4, '/im/member', 'generic/im_group_member', NULL, 1, 0, 'C', '0', '0', 'im:table:list', 'system', 103, 1, now(), 'im'),
  (1705, '收藏管理', 1700, 5, '/im/favorite', 'generic/im_favorite', NULL, 1, 0, 'C', '0', '0', 'im:table:list', 'system', 103, 1, now(), 'im'),
  (1706, '会话设置', 1700, 6, '/im/setting', 'generic/im_conversation_setting', NULL, 1, 0, 'C', '0', '0', 'im:table:list', 'system', 103, 1, now(), 'im'),
  (1720, '支付管理', 0, 87, '/pay', 'Layout', NULL, 1, 0, 'M', '0', '0', '', 'system', 103, 1, now(), 'pay'),
  (1721, '支付订单', 1720, 1, '/pay/orders', 'generic/pay_order', NULL, 1, 0, 'C', '0', '0', 'pay:table:list', 'system', 103, 1, now(), 'pay'),
  (1722, '支付发票', 1720, 2, '/pay/invoices', 'generic/pay_invoice', NULL, 1, 0, 'C', '0', '0', 'pay:table:list', 'system', 103, 1, now(), 'pay')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,order_num=EXCLUDED.order_num,path=EXCLUDED.path,component=EXCLUDED.component,menu_type=EXCLUDED.menu_type,visible='0',status='0',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES
  (1801, '查询', 1701, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:query', '#', 103, 1, now(), 'button'),
  (1802, '新增', 1701, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:add', '#', 103, 1, now(), 'button'),
  (1803, '编辑', 1701, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:edit', '#', 103, 1, now(), 'button'),
  (1804, '删除', 1701, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:remove', '#', 103, 1, now(), 'button'),
  (1805, '查询', 1702, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:query', '#', 103, 1, now(), 'button'),
  (1806, '新增', 1702, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:add', '#', 103, 1, now(), 'button'),
  (1807, '编辑', 1702, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:edit', '#', 103, 1, now(), 'button'),
  (1808, '删除', 1702, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:remove', '#', 103, 1, now(), 'button'),
  (1809, '查询', 1703, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:query', '#', 103, 1, now(), 'button'),
  (1810, '新增', 1703, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:add', '#', 103, 1, now(), 'button'),
  (1811, '编辑', 1703, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:edit', '#', 103, 1, now(), 'button'),
  (1812, '删除', 1703, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:remove', '#', 103, 1, now(), 'button'),
  (1813, '查询', 1704, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:query', '#', 103, 1, now(), 'button'),
  (1814, '新增', 1704, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:add', '#', 103, 1, now(), 'button'),
  (1815, '编辑', 1704, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:edit', '#', 103, 1, now(), 'button'),
  (1816, '删除', 1704, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:remove', '#', 103, 1, now(), 'button'),
  (1817, '查询', 1705, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:query', '#', 103, 1, now(), 'button'),
  (1818, '新增', 1705, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:add', '#', 103, 1, now(), 'button'),
  (1819, '编辑', 1705, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:edit', '#', 103, 1, now(), 'button'),
  (1820, '删除', 1705, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:remove', '#', 103, 1, now(), 'button'),
  (1821, '查询', 1706, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:query', '#', 103, 1, now(), 'button'),
  (1822, '新增', 1706, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:add', '#', 103, 1, now(), 'button'),
  (1823, '编辑', 1706, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:edit', '#', 103, 1, now(), 'button'),
  (1824, '删除', 1706, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'im:table:remove', '#', 103, 1, now(), 'button'),
  (1825, '查询', 1721, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:query', '#', 103, 1, now(), 'button'),
  (1826, '新增', 1721, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:add', '#', 103, 1, now(), 'button'),
  (1827, '编辑', 1721, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:edit', '#', 103, 1, now(), 'button'),
  (1828, '删除', 1721, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:remove', '#', 103, 1, now(), 'button'),
  (1829, '查询', 1722, 1, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:query', '#', 103, 1, now(), 'button'),
  (1830, '新增', 1722, 2, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:add', '#', 103, 1, now(), 'button'),
  (1831, '编辑', 1722, 3, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:edit', '#', 103, 1, now(), 'button'),
  (1832, '删除', 1722, 4, '', NULL, NULL, 1, 0, 'F', '0', '0', 'pay:table:remove', '#', 103, 1, now(), 'button')
ON CONFLICT (menu_id) DO UPDATE SET menu_name=EXCLUDED.menu_name,parent_id=EXCLUDED.parent_id,menu_type='F',perms=EXCLUDED.perms,update_time=now();

INSERT INTO sys_role_menu (role_id, menu_id) VALUES
  (1,1700), (1,1720), (1,1701), (1,1801), (1,1802), (1,1803), (1,1804), (1,1702), (1,1805), (1,1806), (1,1807), (1,1808), (1,1703), (1,1809), (1,1810), (1,1811), (1,1812), (1,1704), (1,1813), (1,1814), (1,1815), (1,1816), (1,1705), (1,1817), (1,1818), (1,1819), (1,1820), (1,1706), (1,1821), (1,1822), (1,1823), (1,1824), (1,1721), (1,1825), (1,1826), (1,1827), (1,1828), (1,1722), (1,1829), (1,1830), (1,1831), (1,1832), (6,1700), (6,1720), (6,1701), (6,1801), (6,1802), (6,1803), (6,1804), (6,1702), (6,1805), (6,1806), (6,1807), (6,1808), (6,1703), (6,1809), (6,1810), (6,1811), (6,1812), (6,1704), (6,1813), (6,1814), (6,1815), (6,1816), (6,1705), (6,1817), (6,1818), (6,1819), (6,1820), (6,1706), (6,1821), (6,1822), (6,1823), (6,1824), (6,1721), (6,1825), (6,1826), (6,1827), (6,1828), (6,1722), (6,1829), (6,1830), (6,1831), (6,1832)
ON CONFLICT DO NOTHING;

INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES
  ('menu','1700','zh-CN','IM 管理'), ('menu','1700','en-US','IM Management'), ('menu','1700','pt-BR','Gestão IM'), ('menu','1700','fr-FR','Gestion IM'), ('menu','1700','ur-PK','IM مینجمنٹ'), ('menu','1700','bn-BD','IM ব্যবস্থাপনা'),
  ('menu','1720','zh-CN','支付管理'), ('menu','1720','en-US','Payment Management'), ('menu','1720','pt-BR','Gestão de Pagamentos'), ('menu','1720','fr-FR','Gestion des paiements'), ('menu','1720','ur-PK','ادائیگی مینجمنٹ'), ('menu','1720','bn-BD','পেমেন্ট ব্যবস্থাপনা'),
  ('menu','1701','zh-CN','消息记录'), ('menu','1701','en-US','Message History'), ('menu','1701','pt-BR','Histórico de mensagens'), ('menu','1701','fr-FR','Historique des messages'), ('menu','1701','ur-PK','پیغام کی تاریخ'), ('menu','1701','bn-BD','বার্তা ইতিহাস'),
  ('table','im_message','zh-CN','消息记录'), ('table','im_message','en-US','Message History'), ('table','im_message','pt-BR','Histórico de mensagens'), ('table','im_message','fr-FR','Historique des messages'), ('table','im_message','ur-PK','پیغام کی تاریخ'), ('table','im_message','bn-BD','বার্তা ইতিহাস'),
  ('menu','1702','zh-CN','好友管理'), ('menu','1702','en-US','Friends'), ('menu','1702','pt-BR','Amigos'), ('menu','1702','fr-FR','Amis'), ('menu','1702','ur-PK','دوست'), ('menu','1702','bn-BD','বন্ধু'),
  ('table','im_friend','zh-CN','好友管理'), ('table','im_friend','en-US','Friends'), ('table','im_friend','pt-BR','Amigos'), ('table','im_friend','fr-FR','Amis'), ('table','im_friend','ur-PK','دوست'), ('table','im_friend','bn-BD','বন্ধু'),
  ('menu','1703','zh-CN','群组管理'), ('menu','1703','en-US','Groups'), ('menu','1703','pt-BR','Grupos'), ('menu','1703','fr-FR','Groupes'), ('menu','1703','ur-PK','گروپس'), ('menu','1703','bn-BD','গ্রুপ'),
  ('table','im_group','zh-CN','群组管理'), ('table','im_group','en-US','Groups'), ('table','im_group','pt-BR','Grupos'), ('table','im_group','fr-FR','Groupes'), ('table','im_group','ur-PK','گروپس'), ('table','im_group','bn-BD','গ্রুপ'),
  ('menu','1704','zh-CN','群成员'), ('menu','1704','en-US','Group Members'), ('menu','1704','pt-BR','Membros do grupo'), ('menu','1704','fr-FR','Membres du groupe'), ('menu','1704','ur-PK','گروپ ممبران'), ('menu','1704','bn-BD','গ্রুপ সদস্য'),
  ('table','im_group_member','zh-CN','群成员'), ('table','im_group_member','en-US','Group Members'), ('table','im_group_member','pt-BR','Membros do grupo'), ('table','im_group_member','fr-FR','Membres du groupe'), ('table','im_group_member','ur-PK','گروپ ممبران'), ('table','im_group_member','bn-BD','গ্রুপ সদস্য'),
  ('menu','1705','zh-CN','收藏管理'), ('menu','1705','en-US','Favorites'), ('menu','1705','pt-BR','Favoritos'), ('menu','1705','fr-FR','Favoris'), ('menu','1705','ur-PK','پسندیدہ'), ('menu','1705','bn-BD','পছন্দসমূহ'),
  ('table','im_favorite','zh-CN','收藏管理'), ('table','im_favorite','en-US','Favorites'), ('table','im_favorite','pt-BR','Favoritos'), ('table','im_favorite','fr-FR','Favoris'), ('table','im_favorite','ur-PK','پسندیدہ'), ('table','im_favorite','bn-BD','পছন্দসমূহ'),
  ('menu','1706','zh-CN','会话设置'), ('menu','1706','en-US','Conversation Settings'), ('menu','1706','pt-BR','Configurações de conversa'), ('menu','1706','fr-FR','Paramètres de conversation'), ('menu','1706','ur-PK','گفتگو کی ترتیبات'), ('menu','1706','bn-BD','কথোপকথন সেটিংস'),
  ('table','im_conversation_setting','zh-CN','会话设置'), ('table','im_conversation_setting','en-US','Conversation Settings'), ('table','im_conversation_setting','pt-BR','Configurações de conversa'), ('table','im_conversation_setting','fr-FR','Paramètres de conversation'), ('table','im_conversation_setting','ur-PK','گفتگو کی ترتیبات'), ('table','im_conversation_setting','bn-BD','কথোপকথন সেটিংস'),
  ('menu','1721','zh-CN','支付订单'), ('menu','1721','en-US','Payment Orders'), ('menu','1721','pt-BR','Pedidos de pagamento'), ('menu','1721','fr-FR','Commandes de paiement'), ('menu','1721','ur-PK','ادائیگی کے آرڈرز'), ('menu','1721','bn-BD','পেমেন্ট অর্ডার'),
  ('table','pay_order','zh-CN','支付订单'), ('table','pay_order','en-US','Payment Orders'), ('table','pay_order','pt-BR','Pedidos de pagamento'), ('table','pay_order','fr-FR','Commandes de paiement'), ('table','pay_order','ur-PK','ادائیگی کے آرڈرز'), ('table','pay_order','bn-BD','পেমেন্ট অর্ডার'),
  ('menu','1722','zh-CN','支付发票'), ('menu','1722','en-US','Payment Invoices'), ('menu','1722','pt-BR','Faturas de pagamento'), ('menu','1722','fr-FR','Factures de paiement'), ('menu','1722','ur-PK','ادائیگی کے انوائسز'), ('menu','1722','bn-BD','পেমেন্ট চালান'),
  ('table','pay_invoice','zh-CN','支付发票'), ('table','pay_invoice','en-US','Payment Invoices'), ('table','pay_invoice','pt-BR','Faturas de pagamento'), ('table','pay_invoice','fr-FR','Factures de paiement'), ('table','pay_invoice','ur-PK','ادائیگی کے انوائسز'), ('table','pay_invoice','bn-BD','পেমেন্ট চালান')
ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text=EXCLUDED.text;
