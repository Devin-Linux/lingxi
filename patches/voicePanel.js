// lingxi voicePanel.js — 语音输入悬浮胶囊（V1.4，2026-11，灵犀拼音）。
//
// 订阅 lingxi-server 的 voice_watch 事件流（$XDG_RUNTIME_DIR/lingxi.sock），
// 在屏幕底部中央显示一枚随状态变形的深色“果冻胶囊”（OpenTypeless 同款思路）：
//
//   recording   脉冲呼吸点 + 滚动波形条 + 计时器 + Esc 取消提示
//   processing  三点指示器 + 流式转写文字（打字机逐字浮现）
//   done        ✓ + 整理版原地快速刷新，1.6s 后收起
//   error       红调胶囊 + 失败原因，2.4s 后收起
//   hidden      淡出下移消失
//
// 状态切换时宽度 0.2s 平滑变形（高度全程恒为 H_CAPSULE，不随文字行数
// 跳变——主人 2026-12-05 拍板：录音/识别期高度起伏显得难看），
// 底边中点保持贴底居中（距底 80px）。
// 胶囊可见期可点击：录音中点击 = 停止并整理（短连接发 voice_stop，与再按
// 热键等效）；完成/失败提示期点击 = 立即收起。除这两下外纯展示层：录音/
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
// 断线自动重连（2s→30s 退避）；destroy 时统一清理定时器/连接，无泄漏。
//
// 布局：胶囊是水平 St.BoxLayout，图标（点/三点/✓/⚠）与内容行（录音行或
// 文字）都是直接子 actor，隐藏的子 actor 不参与分配，宽度按可见子 actor
// 的自然宽（get_preferred_width）计算——文字状态按目标文本估宽（clamp 到
// 上下限）给 Label 定宽，超宽由 Pango 头部省略（保留最近的尾部）；高度
// 全程恒为 H_CAPSULE 单行。

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import Pango from 'gi://Pango';
import GLib from 'gi://GLib';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const BAR_COUNT = 12;      // 滚动波形条数（最新采样在最右，历史向左推）
const BAR_W = 5;           // 波形条宽 px
const BAR_MIN_H = 4;       // 波形条最小高度 px
const BAR_MAX_H = 18;      // 波形条满幅高度 px（胶囊内）
const H_CAPSULE = 46;      // 胶囊高 px（全程恒定，单行）
const TEXT_MIN_W = 180;    // 文字区最小宽 px
const TEXT_MAX_W = 560;    // 文字区最大宽 px（超出由头部省略号截尾）
const CHAR_W = 19;         // 中文单字估宽 px（13.5pt），用于行数估算
const MAX_CHARS = 90;      // 文字超出后只保留末尾（“…+最近 88 字”），胶囊不无限变高
const LEVEL_FLOOR = 40.0;  // rms 下限：低于此视为环境噪声，不抬升滚动峰值
const BOTTOM_MARGIN = 80;  // 胶囊距主屏底边 px
const HIDE_DONE_MS = 1600; // 完成提示停留时长
const HIDE_ERROR_MS = 2400;// 失败提示停留时长

export class LingxiVoicePanel {
    constructor() {
        this._destroyed = false;
        this._conn = null;
        this._in = null;
        this._reconnectId = 0;
        this._backoff = 2000;
        this._state = 'hidden';
        this._editMode = false;  // P4 第二批: 语音编辑会话（server phase mode=edit）
        this._typeTimer = 0;   // 打字机
        this._pulseId = 0;     // 录音脉冲点
        this._dotsId = 0;      // 整理三点指示器
        this._timerId = 0;     // 录音计时器
        this._t0 = 0;          // 录音开始时刻（monotonic us）
        this._hideId = 0;
        this._geo = {w: 300, h: H_CAPSULE};  // 当前几何目标（变了才 ease）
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

        // 图标列：录音=脉冲点，整理=三点，完成=✓，失败=⚠（互斥可见）。
        this._dot = new St.Widget({
            style_class: 'lingxi-capsule-dot', width: 10, height: 10});
        this._dots = new St.BoxLayout({style_class: 'lingxi-capsule-dots'});
        for (let i = 0; i < 3; i++) {
            const d = new St.Widget({
                style_class: 'lingxi-capsule-dot3', width: 7, height: 7});
            d.set_opacity(100);
            d.set_y_align(Clutter.ActorAlign.CENTER);
            this._dots.add_child(d);
        }
        this._check = new St.Label({
            style_class: 'lingxi-capsule-check', text: '✓'});
        this._warn = new St.Label({
            style_class: 'lingxi-capsule-warnicon', text: '⚠'});

        // 录音内容行：波形条 + 计时器 + Esc 提示。
        this._recRow = new St.BoxLayout({style_class: 'lingxi-capsule-recrow'});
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
            style_class: 'lingxi-capsule-timer', text: '00:00'});
        this._hint = new St.Label({
            style_class: 'lingxi-capsule-hint', text: 'Esc 取消'});
        // P4 第二批 语音编辑徽标（server phase 事件 mode=edit 时显示）
        this._badge = new St.Label({
            style_class: 'lingxi-capsule-hint', text: '✎改写'});
        this._recRow.add_child(this._badge);
        this._recRow.add_child(this._bars);
        this._recRow.add_child(this._timer);
        this._recRow.add_child(this._hint);

        this._text = new St.Label({style_class: 'lingxi-capsule-text', text: ''});
        // 恒高单行：不换行；超宽从头部省略，保住最近的尾部（与 _fitTarget
        // 「只保留末尾」同向——上屏的是全文，胶囊只是确认窗口）。
        this._text.clutter_text.ellipsize = Pango.EllipsizeMode.START;

        for (const c of [this._dot, this._dots, this._check, this._warn,
                         this._recRow, this._text]) {
            c.set_y_align(Clutter.ActorAlign.CENTER);
            c.visible = false;
        }
        this._panel.add_child(this._dot);
        this._panel.add_child(this._dots);
        this._panel.add_child(this._check);
        this._panel.add_child(this._warn);
        this._panel.add_child(this._recRow);
        this._panel.add_child(this._text);
    }

    // ---- 生命周期（extension.js 挂载） ----

    addToShell() {
        Main.layoutManager.addChrome(this._panel, {});
        this._connect();
    }

    destroy() {
        this._destroyed = true;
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
            // 计时器显示「已讲/上限」。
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
            this._enterDone(ev.text ? ev.text : '');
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
        if (this._dotsId) {
            GLib.source_remove(this._dotsId);
            this._dotsId = 0;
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
        this._state = 'recording';
        this._applySkin(false);
        this._hint.text = this._editMode ? 'F9 结束' : 'Esc 取消';
        // 「已讲/上限」（0:12/1:00，剩余可直读）。
        const maxS = Math.round(this._maxMs / 1000);
        const maxLabel = `/${Math.floor(maxS / 60)}:${String(maxS % 60).padStart(2, '0')}`;
        this._timer.text = `0:00${maxLabel}`;
        this._t0 = GLib.get_monotonic_time();
        this._timerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
            const s = Math.floor((GLib.get_monotonic_time() - this._t0) / 1e6);
            this._timer.text = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}${maxLabel}`;
            return GLib.SOURCE_CONTINUE;
        });
        // 脉冲点呼吸（与说话音量无关的“就绪”信号，音量驱动的是波形条）。
        let bright = false;
        this._pulseId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 650, () => {
            bright = !bright;
            this._dot.ease({opacity: bright ? 110 : 255,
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
        this._state = 'processing';
        this._applySkin(false);
        this._startDots();
        this._relayout();
    }

    _enterDone(text) {
        if (!this._panel.visible)
            return;
        this._cancelHide();
        this._stopLoops();
        this._state = 'done';
        this._applySkin(false);
        this.setTargetText(text, true);
        this._relayout();
        this._scheduleHide(HIDE_DONE_MS);
    }

    _enterError(msg) {
        if (!this._panel.visible)
            return;
        this._cancelHide();
        this._stopLoops();
        this._state = 'error';
        this._applySkin(true);
        this.setTargetText(msg, true);
        this._relayout();
        this._scheduleHide(HIDE_ERROR_MS);
    }

    /** 图标/内容行互斥可见 + error 态换红调皮肤。 */
    _applySkin(isError) {
        this._dot.visible = this._state === 'recording';
        this._dots.visible = this._state === 'processing';
        this._check.visible = this._state === 'done';
        this._warn.visible = this._state === 'error';
        this._recRow.visible = this._state === 'recording';
        this._badge.visible = this._state === 'recording' && !!this._editMode;
        this._text.visible = this._state !== 'recording';
        this._text.style_class = isError
            ? 'lingxi-capsule-text lingxi-capsule-errtext'
            : 'lingxi-capsule-text';
        this._panel.style_class = isError
            ? 'lingxi-capsule lingxi-capsule-error'
            : 'lingxi-capsule';
    }

    _startDots() {
        const dots = this._dots.get_children();
        let i = 0;
        this._dotsId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 420, () => {
            for (let k = 0; k < dots.length; k++) {
                dots[k].ease({opacity: k === i ? 255 : 100,
                              duration: this._animMs(380),
                              mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD});
            }
            i = (i + 1) % dots.length;
            return GLib.SOURCE_CONTINUE;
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
    }

    // ---- 几何与显隐 ----

    _animMs(ms) {
        try {
            return St.Settings.get().enable_animations ? ms : 1;
        } catch (e) {
            return ms;
        }
    }

    /** 录音行实际内容宽（px，含点标/间距/内边距/余量）。
     *  实测面板级 get_preferred_width 会漏算行内 label 文字宽：时长徽标
     *  0:04/1:00 加宽后计时器/提示被截成「0:0…/Esc …」。布局常量都在本
     *  文件里（BAR_COUNT/BAR_W、9.5pt 等宽计时器 9 字符、9pt 提示），直接
     *  拼装最稳；行内加减内容时这里同步。 */
    _recW() {
        let w = 10 /*点标*/ + 104 /*波形 12*5+11*4*/ + 72 /*计时器 0:00/1:00*/;
        w += this._badge.visible ? 46 : 0;  // ✎改写 徽标（语音编辑）
        w += 50;                            // Esc 取消 / F9 结束
        w += (this._badge.visible ? 4 : 3) * 12 + 10 + 36;  // 行间距+面板间距+内边距
        return w + 16;                      // 余量
    }

    /** 按状态计算目标几何并应用；底边中点保持贴底居中。 */
    _relayout() {
        if (this._destroyed || !this._panel.visible)
            return;
        let w, h;
        if (this._state === 'recording') {
            [, w] = this._panel.get_preferred_width(-1);  // 自然宽（含内边距）
            w = Math.max(w, this._recW(), 320);
            h = H_CAPSULE;
        } else {
            const chars = Array.from(this._target).length;
            const textW = Math.max(
                TEXT_MIN_W, Math.min(TEXT_MAX_W, chars * CHAR_W + 8));
            this._text.set_width(textW);
            [, w] = this._panel.get_preferred_width(-1);
            h = H_CAPSULE;  // 恒高：不随文字行数跳变（超宽走头部省略）
        }
        if (w === this._geo.w && h === this._geo.h)
            return;
        this._geo = {w, h};
        const m = Main.layoutManager.primaryMonitor;
        const x = m.x + Math.round((m.width - w) / 2);
        const y = m.y + m.height - BOTTOM_MARGIN - h;
        this._panel.ease({x, y, width: w, height: h,
                          duration: this._animMs(200),
                          mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    /** 首次显示：直接摆到录音态目标位置（不动画），随后淡入。 */
    _placeFirst() {
        let w;
        [, w] = this._panel.get_preferred_width(-1);
        w = Math.max(w, this._recW(), 320);  // 同 _relayout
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
        else if (this._state === 'done' || this._state === 'error')
            this._hide();               // 提示期点击 = 立即收起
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
        try {
            const client = new Gio.SocketClient();
            this._conn = client.connect(
                Gio.UnixSocketAddress.new(`${dir}/lingxi.sock`), null);
            const req = `${JSON.stringify({op: 'voice_watch'})}\n`;
            this._conn.get_output_stream().write_all(req, null);
            this._in = Gio.DataInputStream.new(this._conn.get_input_stream());
            this._backoff = 2000;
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
