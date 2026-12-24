// lingxi voicePanel.js — 语音输入悬浮胶囊（A29，2026-12-23 对齐 win 设计；
// V1.4 2026-11 初版）。
//
// 订阅 lingxi-server 的 voice_watch 事件流（$XDG_RUNTIME_DIR/lingxi.sock），
// 在屏幕底部中央显示一枚随状态变形的近黑胶囊（win _VoiceCapsule 12-21
// 收敛版同款设计，2026-12-23 主人拍板「设计整合与 Windows 端保持一致」）：
//
//   recording   话筒圆钮（呼吸）+「正在听…」+ 滚动波形条 + 已讲计时
//               + Esc 取消提示（果冻形全圆端；win 12-21 同款：计时只显
//               已讲，/上限与本地/云端标签已撤）
//   processing  纯文字卡：「识别中…」小字 + 转写大字折行 ≤3 行（打字机
//               逐字浮现；12-05 恒高单行拍板本轮撤除——与 win 卡片对齐）；
//               尚无转写字的独占态=胶囊保持录音态几何不变（说完话瞬间
//               零跳变、文字直接换「识别中…」居中；2026-12-24 主人实机
//               两轮拍板：先居中，再「大小不要变」撤 12-24 早前收单行案）
//   final       即收（win「上屏完成即收窗、无 ✓ 残留」同款：上屏文本
//               本身即确认；done 态已撤）
//   error       ✗ + 失败原因红字卡，2s 后收起（win 同款）
//   hidden      淡出下移消失
//
// 状态切换时几何 0.2s 平滑变形；录音态恒高 46px，整理卡高随折行数自适应
// （≤3 行）；底边中点保持贴底居中（距底 80px）。
// 胶囊可见期可点击：录音中点击 = 停止并整理（短连接发 voice_stop，与再按
// 热键等效）；错误卡提示期点击 = 立即收起。除这两下外纯展示层：录音/
// 识别/上屏仍由 fcitx5 addon + lingxi-server 完成。
//
// 事件流（一行一个 JSON）：
//   {"type":"phase","phase":"recording|processing","partial":"…"}
//   {"type":"level","rms":12.3}       每 ~64ms 一个电平
//   {"type":"partial","text":"…"}     流式转写更新
//   {"type":"final","text":"…"}       整理完成（addon 随后上屏）
//   {"type":"error","error":"…"} / {"type":"idle"} / {"type":"ping"}
//
// 由 scripts/apply-kimpanel-patch.sh 拷贝进扩展目录并在 extension.js 挂载，
// 样式见同脚本写入 stylesheet.css 的 lingxi-capsule 段。
// 断线自动重连（1s→30s 退避）+ socket 重建监视即连：server 换版重启（socket
// unlink+重建）时扩展不再干等退避计时，文件一重建立即重连——否则双击开录
// 撞上退避窗口会掉进 addon 的 preedit 文本兜底（12-24 主人实机「第一次没
// 出胶囊、原地出现旧时间提示」根因）；destroy 时统一清理定时器/连接/监视，
// 无泄漏。
//
// 布局：胶囊是水平 St.BoxLayout，话筒圆钮（录音态）、录音行（正在听…/
// 波形/计时/提示）与文字卡（识别中…小字+转写折行）是互斥可见的直接子
// actor。宽度走布局常量拼装（_recW）：本环境面板级 get_preferred_width
// 不可靠——返回未套本扩展 CSS 的默认主题节点宽（间距/内边距/行内文字
// 宽全缺），撤估宽改自然宽后胶囊塌到 240 兜底、行内 label 压扁成点
// （主人 12-22 截图「宽度又太小」打回）；首版估宽偏大留 ~100px 空白
// （「后面空了很多」）是同一机制的另一面，终案=常量与 CSS 同源对齐。
// 文字卡宽按目标文本估（clamp 200–410，win 同款 400 级）、高按行数计算，
// 错误卡单行按字符估宽；超长转写只保留最近的尾部（上屏的是全文）。

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Pango from 'gi://Pango';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const BAR_COUNT = 16;      // 滚动波形条数（最新采样在最右，历史向左推；波形区 16*4+15*3=109px，win ~106 逻辑px 同款）
const BAR_W = 4;           // 波形条宽 px（win 波形区 ~80px 同款窄条）
const BAR_MIN_H = 4;       // 波形条最小高度 px
const BAR_MAX_H = 18;      // 波形条满幅高度 px（胶囊内）
const H_CAPSULE = 46;      // 录音胶囊高 px（win 同款 46 逻辑px）
const CARD_MIN_W = 200;    // 文字卡最小宽 px（win 同款）
const CARD_MAX_W = 410;    // 文字卡最大宽 px（win 同款 400 级；取 410 使 77 字满载恰折 3 行）
const CHAR_W = 19;         // 中文单字估宽 px（11pt），用于文字卡估宽
const MAX_CHARS = 78;      // 文字卡转写上限（win 同款 ~78 字 ≈3 行；超出保尾部）
const LEVEL_FLOOR = 40.0;  // rms 下限：低于此视为环境噪声，不抬升滚动峰值
const BOTTOM_MARGIN = 80;  // 胶囊距主屏底边 px
const HIDE_ERROR_MS = 2000;// 失败提示停留时长（win 同款 2s；完成即收无停留）

export class LingxiVoicePanel {
    constructor() {
        this._destroyed = false;
        this._conn = null;
        this._in = null;
        this._reconnectId = 0;
        this._backoff = 1000;
        this._monitor = null;
        this._state = 'hidden';
        this._editMode = false;  // P4 第二批: 语音编辑会话（server phase mode=edit）
        this._typeTimer = 0;   // 打字机
        this._pulseId = 0;     // 录音话筒钮呼吸
        this._timerId = 0;     // 录音计时器
        this._t0 = 0;          // 录音开始时刻（monotonic us）
        this._hideId = 0;
        this._geo = {w: 300, h: H_CAPSULE};  // 当前几何目标（变了才 ease）
        this._holdW = 0;  // 识别中独占态保持的录音态宽（enterProcessing 记账）
        this._hist = new Array(BAR_COUNT).fill(0);  // hist[0]=最新采样
        this._peak = LEVEL_FLOOR;
        this._shown = '';
        this._target = '';

        this._build();
    }

    // ---- actor 树 ----

    _build() {
        this._panel = new St.BoxLayout({
            style_class: 'lingxi-capsule',
            reactive: false,  // 仅可见期置 true（点击停止/收起），平时穿透
            visible: false,
            opacity: 0,
        });
        this._panel.connect('button-press-event', (a, ev) => this._onClick(ev));

        // 话筒圆钮（win CAP_MIC_ON 同款深灰圆 + 白 mic glyph）：录音态呼吸。
        this._mic = new St.Bin({
            style_class: 'lingxi-capsule-mic', width: 34, height: 34,
            x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        this._mic.set_child(new St.Icon({
            style_class: 'lingxi-capsule-micicon',
            icon_name: 'microphone-sensitivity-high-symbolic',
            width: 16, height: 16}));

        // 录音内容行：正在听… + 波形条 + 计时器 + Esc 提示（win 同款排列）。
        this._recRow = new St.BoxLayout({style_class: 'lingxi-capsule-recrow'});
        this._listen = new St.Label({
            style_class: 'lingxi-capsule-listen', text: '正在听…'});
        // 行内 label 默认 FILL 对齐会被拉到行高（行高由最大字号的「正在听…」
        // 决定），ClutterText 从分配框顶部画字——小字号计时/提示视觉偏高
        // （实测偏离中线 ~4px，主人 12-22「高度方向没有居中」打回）。统一
        // 改居中：各 label 自然高、共享同一中线。
        this._bars = new St.BoxLayout({style_class: 'lingxi-capsule-bars'});
        for (let j = 0; j < BAR_COUNT; j++) {
            const bar = new St.Widget({
                style_class: 'lingxi-capsule-bar', width: BAR_W,
                height: BAR_MIN_H});
            // 水平容器内默认 FILL 会把条拉伸到容器高，改居中让 ease 高度生效。
            bar.set_y_align(Clutter.ActorAlign.CENTER);
            // 越靠右（越新）越亮，历史向左渐隐。
            bar.set_opacity(120 + Math.round(135 * j / (BAR_COUNT - 1)));
            this._bars.add_child(bar);
        }
        this._timer = new St.Label({
            style_class: 'lingxi-capsule-timer', text: '0:00'});
        this._hint = new St.Label({
            style_class: 'lingxi-capsule-hint', text: 'Esc 取消'});
        // P4 第二批 语音编辑徽标（server phase 事件 mode=edit 时显示）
        this._badge = new St.Label({
            style_class: 'lingxi-capsule-hint', text: '✎改写'});
        this._recRow.add_child(this._badge);
        this._recRow.add_child(this._listen);
        this._recRow.add_child(this._bars);
        this._recRow.add_child(this._timer);
        this._recRow.add_child(this._hint);

        // 整理/错误文字卡（win 12-21 纯文字卡）：识别中… 小字 + 转写大字折行
        // （错误卡隐藏小字、单行红字 ✗ + 原因）。卡片皮肤 class（含 padding
        // 10px）只挂 _panel（_applySkin 动态换），这里**不能再挂**——双 class
        // =双 padding：diag 实机数 card 分配高 24、label 起点再 +10 → 文本
        // 中心偏下面板中点 8px（12-24 主人截图「识别中偏下」根因）。
        this._card = new St.BoxLayout({vertical: true});
        this._cardLabel = new St.Label({
            style_class: 'lingxi-capsule-label', text: '识别中…'});
        this._text = new St.Label({style_class: 'lingxi-capsule-text', text: ''});
        this._card.add_child(this._cardLabel);
        this._card.add_child(this._text);

        for (const c of [this._listen, this._timer, this._hint, this._badge,
                         this._cardLabel])
            c.set_y_align(Clutter.ActorAlign.CENTER);  // 见上：小字防偏高
        // _cardLabel 另服务「识别中」独占态（46 胶囊里单行居中，见 _relayout）
        for (const c of [this._mic, this._recRow, this._card]) {
            c.set_y_align(Clutter.ActorAlign.CENTER);
            c.visible = false;
        }
        // 卡片横竖都吃满面板（独占态 label 水平/垂直居中的前置：_card 不吃
        // 满富余，其内子 actor 的居中就无处施展——水平同款机制 12-24 实机
        // 已验证生效）。
        this._card.set_x_expand(true);
        this._card.set_y_expand(true);
        this._panel.add_child(this._mic);
        this._panel.add_child(this._recRow);
        this._panel.add_child(this._card);
    }

    // ---- 生命周期（extension.js 挂载） ----

    addToShell() {
        Main.layoutManager.addChrome(this._panel, {});
        this._connect();
    }

    destroy() {
        this._destroyed = true;
        if (this._monitor) {
            this._monitor.cancel();
            this._monitor = null;
        }
        this._disconnect();
        this._stopLoops();
        if (this._typeTimer) {
            GLib.source_remove(this._typeTimer);
            this._typeTimer = 0;
        }
        this._cancelHide();
        try {
            Main.layoutManager.removeChrome(this._panel);
        } catch (e) {
            // 未挂载过则忽略
        }
        this._panel.destroy();
    }

    // ---- 事件分发 ----

    _onEvent(ev) {
        switch (ev.type) {
        case 'phase':
            // P4 第二批: mode=edit = 语音编辑会话（F9 改写上一段），录音行
            // 显示"✎改写"徽标；普通会话无此字段，徽标自复位。
            this._editMode = ev.mode === 'edit';
            // 最长录音时长 ms（LINGXI_VOICE_MAX_MS；watch 快照同字段）——
            // A29 起计时器只显已讲（win 12-21 同款），此值留作上限兜底。
            this._maxMs = ev.max_ms;
            if (ev.phase === 'recording')
                this._enterRecording(ev.partial ? ev.partial : '');
            else if (ev.phase === 'processing')
                this._enterProcessing();
            else if (ev.phase === 'confirming')
                this._hide();  // 编辑窗确认制（2026-12-22）：弹编辑窗即收状态胶囊（win 同款）
            break;
        case 'level':
            if (this._state === 'recording')
                this._onLevel(ev.rms ? ev.rms : 0);
            break;
        case 'partial':
            if (this._state === 'recording' || this._state === 'processing')
                this.setTargetText(ev.text ? ev.text : '', false);
            break;
        case 'final':
            // A29（2026-12-23 对齐 win 12-21「结束即收」）：上屏文本本身即
            // 确认，无 ✓ 残留——胶囊直接收起（编辑窗确认制下文本本来就在
            // 编辑窗过目）。
            this._hide();
            break;
        case 'error':
            this._enterError(ev.error ? ev.error : '识别失败');
            break;
        case 'idle':
            this._hide();
            break;
        default:
            break;  // ping 等心跳
        }
    }

    // ---- 状态机 ----

    _stopLoops() {
        if (this._pulseId) {
            GLib.source_remove(this._pulseId);
            this._pulseId = 0;
        }
        if (this._timerId) {
            GLib.source_remove(this._timerId);
            this._timerId = 0;
        }
    }

    _resetText() {
        if (this._typeTimer) {
            GLib.source_remove(this._typeTimer);
            this._typeTimer = 0;
        }
        this._shown = '';
        this._target = '';
        this._text.text = '';
        this._hist.fill(0);
        this._peak = LEVEL_FLOOR;
        this._renderBars(true);
    }

    _enterRecording(partial) {
        this._cancelHide();
        this._resetText();
        this._holdW = 0;  // 新会话清旧账，独占态宽只认本轮录音态
        this._state = 'recording';
        this._applySkin(false);
        this._hint.text = this._editMode ? 'F9 结束' : 'Esc 取消';
        // 计时只显已讲（win 12-21 同款：/上限已撤）。
        this._timer.text = '0:00';
        this._t0 = GLib.get_monotonic_time();
        this._timerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
            const s = Math.floor((GLib.get_monotonic_time() - this._t0) / 1e6);
            this._timer.text = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
            return GLib.SOURCE_CONTINUE;
        });
        // 话筒圆钮呼吸（win 呼吸圈同义的“就绪”信号，音量驱动的是波形条）。
        let bright = false;
        this._pulseId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 650, () => {
            bright = !bright;
            this._mic.ease({opacity: bright ? 140 : 255,
                            duration: this._animMs(650),
                            mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD});
            return GLib.SOURCE_CONTINUE;
        });
        if (partial)
            this.setTargetText(partial, true);  // 中途接入恢复
        this._show();
        this._relayout();  // 提示期内直接再开一轮时，胶囊要收回到录音态几何
    }

    _enterProcessing() {
        if (!this._panel.visible)
            return;
        this._cancelHide();
        this._stopLoops();
        // 改 state 前记账：独占态沿用录音态宽（_geo 即当前几何，录音期恒
        // _recW() 不随波形/计时变），说完话瞬间胶囊零跳变（12-24 主人拍板）。
        this._holdW = this._state === 'recording' ? this._geo.w : 0;
        this._state = 'processing';
        this._applySkin(false);
        this._relayout();
    }

    _enterError(msg) {
        if (!this._panel.visible)
            return;
        this._cancelHide();
        this._stopLoops();
        this._state = 'error';
        this._applySkin(true);
        this.setTargetText('✗ ' + (msg ? msg : '识别失败'), true);
        this._relayout();
        this._scheduleHide(HIDE_ERROR_MS);  // win 同款 2s 自收
    }

    /** 录音行/文字卡互斥可见 + 卡片态换 12px 圆角皮肤（win 同款分区）。 */
    _applySkin(isError) {
        const rec = this._state === 'recording';
        this._mic.visible = rec;
        this._recRow.visible = rec;
        this._listen.visible = rec;
        this._badge.visible = rec && !!this._editMode;
        this._card.visible = !rec;  // processing / error
        this._cardLabel.visible = this._state === 'processing';
        // 「识别中」独占态（2026-12-24 主人实机「文字上下左右居中」；win 12-21
        // 「识别中独占态居中」同款）：尚无转写字时空 _text 仍占一行（卡最小宽
        // 200 兜底），把「识别中…」顶在左上——无字即藏，首字打出再显（_render）。
        this._text.visible =
            this._state === 'error' || this._shown.length > 0;
        // 折行只在整理卡开启（错误卡单行，win 同款）
        this._text.clutter_text.line_wrap = this._state === 'processing';
        this._text.style_class = isError
            ? 'lingxi-capsule-text lingxi-capsule-errtext'
            : 'lingxi-capsule-text';
        this._panel.style_class = rec
            ? 'lingxi-capsule' : 'lingxi-capsule lingxi-capsule-card';
        this._syncCardLabel();
    }

    /** 独占态（无转写字）卡片标签「上下左右居中」：水平=expand（吃满面板
     *  富余）+ align CENTER（actor 在富余里居中）+ clutter_text Pango CENTER
     *  （文本在 actor 内再居中一道）——两道独立机制，任一生效即居中；
     *  转写卡小字回归左上（win 卡片同款）。必须挂在 _applySkin（状态切换
     *  必经）+ _render（首字打出）两处：独占态进入走 enterProcessing 不
     *  经过 _render，只挂 _render 会吃到上次会话遗留的靠左属性（12-24 主人
     *  复打回根因之二；根因之一=x_align 无 expand 时 cell=自然宽、无富余
     *  可居中）。 */
    _syncCardLabel() {
        const solo = this._state === 'processing' && this._shown.length === 0;
        this._cardLabel.set_x_expand(solo);
        this._cardLabel.set_x_align(solo
            ? Clutter.ActorAlign.CENTER
            : Clutter.ActorAlign.START);
        // 垂直同构（水平实机已验证的模式搬到 y 轴）：label 吃满 _card 主轴
        // 富余后 CENTER 才有富余可居中（仅 align 无 expand 时 cell=自然高）。
        this._cardLabel.set_y_expand(solo);
        this._cardLabel.set_y_align(Clutter.ActorAlign.CENTER);
        try {
            this._cardLabel.clutter_text.set_alignment(
                solo ? Pango.Alignment.CENTER : Pango.Alignment.LEFT);
        } catch (e) {
            // clutter_text 未就绪（构造早期）则略——下次状态切换再设
        }
    }

    /** 临时诊断（12-24 主人实机「识别中…垂直偏下」复核）：独占态布局动画
     *  结束后把三层 actor 的 allocation 打进 journal（`journalctl -b -g
     *  lingxi-capsule` 可取），实机数值定位后随修复确认摘除。 */
    _diagLabelPos() {
        if (this._destroyed)
            return;
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 300, () => {
            if (this._destroyed || this._state !== 'processing')
                return GLib.SOURCE_REMOVE;
            const p = this._panel.allocation, c = this._card.allocation,
                  l = this._cardLabel.allocation;
            log(`lingxi-capsule diag: panel y=${p.y1}..${p.y2} h=${p.y2 - p.y1}` +
                ` | card y=${c.y1}..${c.y2} h=${c.y2 - c.y1}` +
                ` | label y=${l.y1}..${l.y2} h=${l.y2 - l.y1}` +
                ` | label中点=${((l.y1 + l.y2) / 2).toFixed(1)}` +
                ` panel中点=${((p.y1 + p.y2) / 2).toFixed(1)}`);
            return GLib.SOURCE_REMOVE;
        });
    }

    // ---- 波形 ----

    _onLevel(rms) {
        // 滚动峰值归一：弱麦克风（实测峰值 ~175/32767）也能满幅跳动。
        if (rms > this._peak)
            this._peak = rms;
        else
            this._peak = Math.max(LEVEL_FLOOR, this._peak * 0.9);
        const v = Math.pow(Math.min(1, rms / this._peak), 0.7);
        for (let i = BAR_COUNT - 1; i > 0; i--)
            this._hist[i] = this._hist[i - 1];
        this._hist[0] = v;
        this._renderBars(false);
    }

    _renderBars(instant) {
        for (let j = 0; j < BAR_COUNT; j++) {  // j=0 最左（最旧），N-1 最右（最新）
            const bar = this._bars.get_child_at_index(j);
            const v = this._hist[BAR_COUNT - 1 - j];
            const h = Math.round(BAR_MIN_H + v * (BAR_MAX_H - BAR_MIN_H));
            if (instant) {
                bar.set_height(h);
            } else {
                bar.ease({height: h, duration: this._animMs(90),
                          mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            }
        }
    }

    // ---- 打字机文字 ----

    /** 超长文本只保留末尾（上屏的是全文，胶囊只是确认窗口）。 */
    _fitTarget(t) {
        const chars = Array.from(t);
        if (chars.length <= MAX_CHARS)
            return t;
        return '…' + chars.slice(chars.length - (MAX_CHARS - 2)).join('');
    }

    setTargetText(t, fast) {
        this._target = this._fitTarget(t ? t : '');
        if (this._typeTimer) {
            GLib.source_remove(this._typeTimer);
            this._typeTimer = 0;
        }
        // 与已显示内容求公共前缀，只把新增部分“打”出来，旧内容不闪烁重排。
        const shown = Array.from(this._shown);
        const target = Array.from(this._target);
        let common = 0;
        while (common < shown.length && common < target.length &&
               shown[common] === target[common])
            common++;
        this._shown = target.slice(0, Math.min(common, shown.length)).join('');
        this._render();
        if (this._shown !== this._target) {
            const interval = fast ? 22 : 45;
            this._typeTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, interval, () => {
                const cur = Array.from(this._shown);
                this._shown =
                    target.slice(0, Math.min(cur.length + 1, target.length)).join('');
                this._render();
                if (this._shown.length === 1)
                    this._relayout();  // 独占态结束：几何从单行展开成转写卡
                if (this._shown === this._target) {
                    this._typeTimer = 0;
                    return GLib.SOURCE_REMOVE;
                }
                return GLib.SOURCE_CONTINUE;
            });
        }
        if (this._state !== 'recording')
            this._relayout();  // 文字增长可能跨行，几何跟着变
    }

    _render(cursor = true) {
        this._text.text = this._shown.length > 0 && cursor
            ? `${this._shown}▌` : this._shown;
        this._text.visible =
            this._state === 'error' || this._shown.length > 0;  // 独占态见 _applySkin
        this._syncCardLabel();  // 首字打出/清空时独占态⇄转写卡切换
    }

    // ---- 几何与显隐 ----

    _animMs(ms) {
        try {
            return St.Settings.get().enable_animations ? ms : 1;
        } catch (e) {
            return ms;
        }
    }

    /** 录音行目标宽（布局常量拼装，与 _build/CSS 一一对应，行内加减内容
     *  这里同步）：话筒 34 +「正在听…」62（11.5pt 4 全宽；加粗 12-22 撤）+
     *  波形 109（16*4+15*3）+ 计时 32 + 提示 51 + 间距 40（面板 10 +
     *  行 10*3）+ 内边距 32 = 360，+12 余量防字体实测偏宽把行内 label 压扁
     *  （压扁比略宽难看得多）。为何不用 get_preferred_width 自然宽：本环境
     *  面板级测宽返回未套扩展 CSS 的默认主题节点宽（间距/内边距/行内文字
     *  宽全缺）——首版估宽偏大留 ~100px 空白（主人 12-23 对比图打回），撤估
     *  宽改自然宽又塌到 240、label 压扁成点（12-22 截图打回），两向实测
     *  均不可靠，唯常量与 CSS 同源可控。 */
    _recW() {
        let w = 34 + 62 + 109 + 32 + 51 + 40 + 32;
        w += this._badge.visible ? 51 : 0;  // ✎改写 徽标（语音编辑，含行距）
        return w + 12;
    }

    /** 单行文本估宽 px（11pt：CJK/全宽字符 14.7，其余半宽 7.35）。 */
    _textW(s) {
        let w = 0;
        for (const ch of Array.from(s ? s : ''))
            w += ch.codePointAt(0) >= 0x2000 ? 14.7 : 7.35;
        return w;
    }

    /** 按状态计算目标几何并应用；底边中点保持贴底居中。 */
    _relayout() {
        if (this._destroyed || !this._panel.visible)
            return;
        let w, h, diag = false;
        if (this._state === 'recording') {
            w = this._recW();
            h = H_CAPSULE;
        } else {
            // 文字卡（win 12-21 纯文字卡）：整理态宽按转写估 clamp 200–410
            // （win 同款 400 级；410 使 77 字满载恰折 3 行）、高按行数计算
            // （12-05 恒高单行拍板 2026-12-23 撤除；测高与测宽同病不可用，
            // 全宽字 14.7px×行高 21，估高只高不矮——矮会裁字）；错误卡单
            // 行按字符估宽收紧。
            if (this._state === 'error') {
                this._text.set_width(-1);
                w = Math.max(this._textW(this._target) + 28 + 12, 120);
                h = 42;
            } else if (this._shown.length === 0) {
                // 「识别中」独占态：宽保持录音态（holdW）——说完话瞬间胶囊
                // 大小不变、只换字「识别中…」（12-24 主人拍板，撤早前收单行
                // 案）；底边中点定位 + label 垂直/水平居中。holdW 缺席（非
                // 录音态直接进 processing）回退旧单行估宽+卡内边距 28。
                w = this._holdW > 0
                    ? this._holdW
                    : this._textW('识别中…') + 28;
                h = H_CAPSULE;
                diag = true;  // 临时：独占态布局后取实机 allocation 数值
            } else {
                const chars = Array.from(this._target).length;
                const textW = Math.max(
                    CARD_MIN_W - 28, Math.min(CARD_MAX_W - 28, chars * CHAR_W + 8));
                this._text.set_width(textW);
                w = textW + 28;  // 卡片左右 padding 14*2（CSS .lingxi-capsule-card）
                const lines = Math.max(1, Math.ceil(chars * 14.7 / textW));
                h = Math.max(H_CAPSULE, 38 + lines * 21);  // 上下 20+小字 18+行高 21
            }
        }
        if (w === this._geo.w && h === this._geo.h) {
            if (diag)
                this._diagLabelPos();  // 零跳变短路（独占态几何常与录音态同）也不漏诊断
            return;
        }
        this._geo = {w, h};
        const m = Main.layoutManager.primaryMonitor;
        const x = m.x + Math.round((m.width - w) / 2);
        const y = m.y + m.height - BOTTOM_MARGIN - h;
        this._panel.ease({x, y, width: w, height: h,
                          duration: this._animMs(200),
                          mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        if (diag)
            this._diagLabelPos();  // 临时：动画到位后打 allocation 进 journal
    }

    /** 首次显示：直接摆到录音态目标位置（不动画），随后淡入。 */
    _placeFirst() {
        const w = this._recW();  // 同 _relayout（布局常量拼装）
        const h = H_CAPSULE;
        this._geo = {w, h};
        this._panel.set_size(w, h);
        const m = Main.layoutManager.primaryMonitor;
        this._panel.set_position(m.x + Math.round((m.width - w) / 2),
                                 m.y + m.height - BOTTOM_MARGIN - h);
    }

    _show() {
        this._cancelHide();
        if (this._panel.visible)
            return;
        this._placeFirst();
        this._panel.reactive = true;
        this._panel.show();
        this._panel.opacity = 0;
        this._panel.translation_y = 14;
        this._panel.ease({opacity: 255, translation_y: 0,
                          duration: this._animMs(200),
                          mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    _hide() {
        if (!this._panel.visible)
            return;
        this._cancelHide();
        this._stopLoops();
        if (this._typeTimer) {
            GLib.source_remove(this._typeTimer);
            this._typeTimer = 0;
        }
        this._state = 'hidden';
        this._panel.reactive = false;
        this._panel.ease({
            opacity: 0, translation_y: 12, duration: this._animMs(220),
            mode: Clutter.AnimationMode.EASE_IN_QUAD,
            onComplete: () => this._panel.hide(),
        });
    }

    _scheduleHide(ms) {
        this._cancelHide();
        this._hideId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._hideId = 0;
            this._hide();
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancelHide() {
        if (this._hideId) {
            GLib.source_remove(this._hideId);
            this._hideId = 0;
        }
    }

    // ---- 点击交互 ----

    _onClick(ev) {
        if (ev.get_button() !== Clutter.BUTTON_PRIMARY)
            return Clutter.EVENT_PROPAGATE;
        if (this._state === 'recording')
            this._sendOp('voice_stop');  // 等效再按一次热键：结束录音并整理
        else if (this._state === 'error')
            this._hide();               // 错误卡提示期点击 = 立即收起
        return Clutter.EVENT_STOP;
    }

    /** 与 addon 同一协议：短连接发一行 op 即断（server 已有该处理路径）。 */
    _sendOp(op) {
        const dir = GLib.getenv('XDG_RUNTIME_DIR');
        if (!dir)
            return;
        try {
            const client = new Gio.SocketClient();
            const conn = client.connect(
                Gio.UnixSocketAddress.new(`${dir}/lingxi.sock`), null);
            conn.get_output_stream().write_all(`${JSON.stringify({op})}\n`, null);
            conn.close(null);
        } catch (e) {
            // server 未起：静默；watch 断线重连机制照常兜底
        }
    }

    // ---- voice_watch 连接 ----

    _connect() {
        this._disconnect();
        const dir = GLib.getenv('XDG_RUNTIME_DIR');
        if (!dir)
            return;
        this._startMonitor(dir);
        try {
            const client = new Gio.SocketClient();
            this._conn = client.connect(
                Gio.UnixSocketAddress.new(`${dir}/lingxi.sock`), null);
            const req = `${JSON.stringify({op: 'voice_watch'})}\n`;
            this._conn.get_output_stream().write_all(req, null);
            this._in = Gio.DataInputStream.new(this._conn.get_input_stream());
            this._backoff = 1000;
            this._readLine();
        } catch (e) {
            this._scheduleReconnect();
        }
    }

    _readLine() {
        const stream = this._in;
        if (!stream)
            return;
        stream.read_line_async(GLib.PRIORITY_DEFAULT, null, (src, res) => {
            if (src !== this._in)  // 期间已重连/销毁，丢弃旧回调
                return;
            let line = null;
            try {
                [line] = src.read_line_finish_utf8(res);
            } catch (e) {
                line = null;
            }
            if (line === null) {
                this._scheduleReconnect();
                return;
            }
            const t = line.trim();
            if (t) {
                try {
                    this._onEvent(JSON.parse(t));
                } catch (e) {
                    // 忽略坏行
                }
            }
            this._readLine();
        });
    }

    _scheduleReconnect() {
        this._disconnectConn();
        if (this._reconnectId || this._destroyed)
            return;
        const delay = this._backoff;
        this._backoff = Math.min(30000, Math.round(delay * 1.6));
        this._reconnectId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delay, () => {
            this._reconnectId = 0;
            this._connect();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** socket 文件监视：server 重启会 unlink+重建 lingxi.sock，monitor 收到
     *  changed 即清退避定时器直接重连（离线时才动作，在线让 readLine 的
     *  错误路径自行走 _scheduleReconnect——两路汇合后 monitor 再补一刀也无
     *  患：连不上就回退避，无死路）。 */
    _startMonitor(dir) {
        if (this._monitor || this._destroyed)
            return;
        try {
            this._monitor = Gio.File.new_for_path(`${dir}/lingxi.sock`)
                .monitor(Gio.FileMonitorFlags.NONE, null);
            this._monitor.connect('changed', () => {
                if (this._destroyed || this._conn)
                    return;
                if (this._reconnectId) {
                    GLib.source_remove(this._reconnectId);
                    this._reconnectId = 0;
                }
                this._connect();
            });
        } catch (e) {
            this._monitor = null;
        }
    }

    _disconnectConn() {
        this._in = null;
        if (this._conn) {
            try {
                this._conn.close(null);
            } catch (e) {
                // 已断开则忽略
            }
            this._conn = null;
        }
    }

    _disconnect() {
        if (this._reconnectId) {
            GLib.source_remove(this._reconnectId);
            this._reconnectId = 0;
        }
        this._disconnectConn();
    }
}
