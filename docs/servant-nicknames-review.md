# 从者别名可信度复核

对照 `7d38db5d` 和本轮[别名表](../src-tauri/src/resources/servant_nicknames.json)，逐项筛查 568 条新增关联。先核对 v26 的图鉴号、名称与职阶，再查有疑问的称呼。下文将「找不到直接用例」「有多个指代」「有来源但地区不同」分开。没有给未列出的花名做普及率背书。

本轮将维护者提供的「水一杯」补到 [484 号卑弥呼＆壱与（伪装者）](https://fgo.wiki/w/从者484)。两位单独的裁阶从者 292 和 364 没有关联这个词。复核后删除了 5 条关联，保留其余 563 条新增关联。下列排序和共用范围未调整。

## 最值得先看的是两处首项变化

在三服 v26 目录上分别用改动前后的 Rust 搜索核心复现。打开编队空位的「选择从者」，确保两位均可选且未设筛选。输入法上屏、结果加载完成后不移动高亮，按回车会选中第一项。结果顺序已实测，回车行为按[筛选和排序](../src/features/team/useServantSearch.ts)及[选择逻辑](../src/features/team/ServantSelectDialog.tsx#L309-L320)核对，未操作桌面界面。

| 输入 | 补录前 → 补录后 | 原因与建议 |
| --- | --- | --- |
| [亚瑟](../src-tauri/src/resources/servant_nicknames.json#L3) | 160 旧剑 → 2 蓝呆、160 旧剑 | 新增「亚瑟王」让 2 与 160 的正式名均匹配前缀，同分时 2 在前。输入完整「亚瑟王」也只有 2。[旧剑也称亚瑟王](https://news.17173.com/z/fgo/content/11082022/105935952.shtml)。建议给 160 补「亚瑟」，让完整输入优先，再复核「亚瑟王」是否共用。 |
| [乳上](../src-tauri/src/resources/servant_nicknames.json#L107) | 78 黑枪呆、119 白枪呆 → 119 白枪呆、78 黑枪呆 | 原来均为片段匹配，本轮只给 119 整词。[白枪呆用例](https://www.sohu.com/a/193230147_421894)和[黑枪呆用例](https://shouyou.gamersky.com/gl/201611/839362_119.shtml)都存在。建议两者共用或只保留原来的「黑乳上」「白乳上」。 |

以上是词表影响排序的例子。同分仍按图鉴目录顺序排列。回放上一版所有完整花名，国服、日服各 261 个、繁体字服 257 个原先有结果的词，首项均未改变。

## 直接用例较弱的 7 个词

已删除 1「麻薯」、36「音乐家」、215「斯卡娣」、386「泳装卡斯特」和 475「狂红阎魔」。以下两项保留。

「较弱」指尚未确认玩家用该写法称呼这个从者。角色身份正确、能搜到目标和玩家经常这样称呼是三件事。

| 词 | 当前关联 | 核对结果与建议 |
| --- | --- | --- |
| [杀龙娘](../src-tauri/src/resources/servant_nicknames.json#L45) | 46 卡米拉 | [图鉴](https://fgo.wiki/w/英灵图鉴/数据)可核对「大龙娘」，未核到同等明确的「杀龙娘」用例。可单独标为职阶简称。 |
| [米袋](../src-tauri/src/resources/servant_nicknames.json#L113) | 125 俵藤太 | [角色资料](https://fgo.wiki/w/俵藤太)能确认这是他的物件。直接称本人为「米袋」的证据较弱。建议按物件联想词复核。 |

## 有来源，需复核共用范围

以下对照 [Mooncell 图鉴的其他名称](https://fgo.wiki/w/英灵图鉴/数据)和具体语境。复核时先决定哪些编号应共享完整匹配。通过片段或同音出现的候选未必是玩家对这个词的称呼。

| 词 | v26 实际表现 | 需要确认的范围 |
| --- | --- | --- |
| [水泥](../src-tauri/src/resources/servant_nicknames.json#L158) | 175、177、419 | [玩家视频](https://www.bilibili.com/video/BV1VqtbzZEGh/)用它指泳装尼禄 175，图鉴也用于泳装尼托 177。只有 175 登记为整词。419 因「水尼基季奇」同音出现，无需据此关联。 |
| [大象](../src-tauri/src/resources/servant_nicknames.json#L185) | 仅 205 伊凡雷帝 | [旅行者对话](https://fgo.wiki/w/旅行者/语音)支持 205，图鉴也用于 244 吉娜可。后者搜索「象神」可找到。 |
| [月球男友](../src-tauri/src/resources/servant_nicknames.json#L89) | 仅 96 岩窟王 | 有[伯爵用例](https://www.bilibili.com/opus/910453974961750066)，但也是[多人泛称](https://m.fgo.wiki/w/FGO黑话·梗·成句/从者相关/月球男友)。不建议据此批量关联。 |
| [李大师](../src-tauri/src/resources/servant_nicknames.json#L214) | 仅 235 杀阶李书文 | 图鉴也用于 102 枪阶李书文。 |
| [黑樱](../src-tauri/src/resources/servant_nicknames.json#L218) | 仅 239 迦摩 | [迦摩用法](https://m.ali213.net/news/gl1903/321055.html)有据，图鉴也用于 383 杜尔伽。 |
| [雨神](../src-tauri/src/resources/servant_nicknames.json#L320) | 372 在首位，未命中 422 | 图鉴同时用于 422。搜「水雨神」为空，已有[泳装雨神用例](https://m.ali213.net/news/gl2408/1487879.html)。可考虑为 422 增加限定称呼。 |
| [水莉莉丝](../src-tauri/src/resources/servant_nicknames.json#L394) | 国服、日服为 266、478 | 既有[枪阶 Λ 的用例](https://game.xiaomi.com/viewpoint/1428155306_1649644070738_16)，也有骑阶莉莉丝的图鉴记录。建议保留现有共用关系。 |

## 陌生但有出处的称呼

- 玛修的「棉花糖」可见[中文玩家用例](https://www.bilibili.com/opus/130210536397951181)。吉尔伽美什的「AUO」取日语「英雄王」的谐音，见[机核的称呼整理](https://www.gcores.com/articles/99511)。
- 116「香蕉」、197「咩提拉」、203「阿维A梦」、215「斯卡哈蒂」见[繁中玩家整理](https://www.ptt.cc/bbs/FATE_GO/M.1559038463.A.89B.html)。346「若茶」见[日服用语介绍](https://game.xiaomi.com/viewpoint/1428155306_1675825384468_230)。地区差异本身不足以否定这些用法，三服共用词表可保留。
- 440「莉莉活」、470「羊弓」、474「王哈Lily」、478「水莉莉活」、488「大幼贞」、489「天草Lily」可在[图鉴别名](https://fgo.wiki/w/英灵图鉴/数据)中核对。
