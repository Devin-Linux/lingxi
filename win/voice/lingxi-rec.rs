// lingxi-rec.exe: Windows 录音器（lingxi 语音输入的 LINGXI_VOICE_RECORD_CMD）。
// 从默认录音设备采集，向 stdout 写 16kHz/单声道/s16le 裸 PCM（无头）。
// 停止 = 进程被杀（server 侧 taskkill /T），无需优雅退出路径。
//
// 采集策略：先试 16k 直采（WAVE_MAPPER）；设备不支持则开 48k，整数倍抽取
// + 盒式平均（抗混叠低通）重采样到 16k（48k 是麦克风最常见原生档）。stdout
// 每 ~64ms 落一次盘，进程被 TerminateProcess 时最多丢最后一批。
//
// 构建：rustc --edition 2021 -O lingxi-rec.rs -o lingxi-rec.exe
#![windows_subsystem = "console"]

use std::io::Write;

const RATE_OUT: u32 = 16_000;

#[repr(C)]
#[derive(Clone, Copy)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    lp_data: *mut u8,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    /// DWORD_PTR（x64=8 字节）：旧手写布局用 u32 + dw_pad 凑 8 字节，x64 上
    /// 歪打正着等价（dw_flags 恰落偏移 24）、x86 上错位 4 字节（dw_flags 读到
    /// dwLoops 永不 DONE=静音）。按标准 WAVEHDR 声明，两架构都对。
    dw_user: usize,
    dw_flags: u32,
    dw_loops: u32,
    lp_next: *mut std::ffi::c_void,
    reserved: usize,
}

#[link(name = "winmm")]
extern "system" {
    fn waveInGetNumDevs() -> u32;
    fn waveInOpen(
        phwi: *mut usize,
        devid: usize,
        fmt: *const WaveFormatEx,
        cb: usize,
        inst: usize,
        flags: u32,
    ) -> u32;
    fn waveInPrepareHeader(h: usize, hdr: *mut WaveHdr, sz: u32) -> u32;
    fn waveInAddBuffer(h: usize, hdr: *mut WaveHdr, sz: u32) -> u32;
    fn waveInStart(h: usize) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(attrs: *mut std::ffi::c_void, manual: u32, init: u32, name: *const u16)
        -> usize;
    fn WaitForSingleObject(h: usize, ms: u32) -> u32;
}

// WAVE_MAPPER = (UINT)-1 零扩展到 UINT_PTR（全 1 会被 open 接受但设备路由
// 是死的——缓冲永不完成，实测踩坑；必须 0x00000000FFFFFFFF）
const WAVE_MAPPER: usize = 0xFFFF_FFFF;
const CALLBACK_EVENT: u32 = 0x0005_0000; // 不是 0x10000（那是 CALLBACK_WINDOW）
const WHDR_DONE: u32 = 0x1;
const FRAMES_PER_BUF: usize = 1024; // 64ms @16k；48k 时同为帧数

/// 48k→16k 重采样器：整数倍抽取 + 3 点盒式平均（抗混叠低通），跨块 carry
/// 从「上一个已消费采样」起保留。旧实现 carry 从下一个未消费位置 split_off
/// ——首块 pos 就越过块尾（1026 > 1024）当场 panic，48k 回退路径从未可用过；
/// 且丢了跨块插值所需的边界样本。
struct Resampler {
    step: f64,
    pos: f64,
    carry: Vec<i16>,
}

impl Resampler {
    fn new(native_rate: u32) -> Resampler {
        Resampler {
            step: native_rate as f64 / RATE_OUT as f64,
            pos: 0.0,
            carry: Vec::new(),
        }
    }

    fn feed(&mut self, samples: &[i16]) -> Vec<i16> {
        let mut src = std::mem::take(&mut self.carry);
        src.extend_from_slice(samples);
        let n = src.len();
        if n == 0 {
            return Vec::new();
        }
        let mut outv = Vec::with_capacity(n * 2 / self.step as usize + 16);
        let integral = self.step.fract() == 0.0 && self.step >= 2.0;
        while self.pos < n as f64 {
            let i0 = self.pos as usize;
            let v = if integral {
                // 整数倍抽取配盒式平均（step=3 → 相邻 3 点均值，低通抗混叠）；
                // 块尾越界用最近样本垫齐（边界平滑误差 ≤1 帧，语音无感）
                let i1 = (i0 + 1).min(n - 1);
                let i2 = (i0 + 2).min(n - 1);
                (src[i0] as f64 + src[i1] as f64 + src[i2] as f64) / 3.0
            } else {
                let i1 = (i0 + 1).min(n - 1);
                let frac = self.pos - i0 as f64;
                src[i0] as f64 * (1.0 - frac) + src[i1] as f64 * frac
            };
            outv.push(v as i16);
            self.pos += self.step;
        }
        // carry 从上一个已消费采样（pos-step 的下标）起保留，下块的插值/平均
        // 才有边界样本；pos 改记相对该样本的偏移
        let start = ((self.pos - self.step).max(0.0) as usize).min(n - 1);
        self.pos -= start as f64;
        self.carry = src.split_off(start);
        outv
    }
}

fn try_open(rate: u32, ev: usize) -> Result<usize, u32> {
    let fmt = WaveFormatEx {
        format_tag: 1, // PCM
        channels: 1,
        samples_per_sec: rate,
        avg_bytes_per_sec: rate * 2,
        block_align: 2,
        bits_per_sample: 16,
        cb_size: 0,
    };
    let mut h: usize = 0;
    // CALLBACK_EVENT：缓冲完成事件置位（文档标准路径；CALLBACK_NULL 轮询
    // flags 在本机驱动下偏移错位/永不置位，实测踩坑）
    let rc = unsafe { waveInOpen(&mut h, WAVE_MAPPER, &fmt, ev, 0, CALLBACK_EVENT) };
    if rc != 0 {
        return Err(rc);
    }
    Ok(h)
}

fn main() {
    if unsafe { waveInGetNumDevs() } == 0 {
        eprintln!("lingxi-rec: no input device");
        std::process::exit(1);
    }
    // 16k 直采优先；48k 原生档走线性插值降采
    let ev = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, std::ptr::null()) };
    let (hwi, native) = match try_open(RATE_OUT, ev) {
        Ok(h) => (h, RATE_OUT),
        Err(_) => match try_open(48_000, ev) {
            Ok(h) => (h, 48_000),
            Err(rc) => {
                eprintln!("lingxi-rec: waveInOpen failed rc={rc}");
                std::process::exit(1);
            }
        },
    };

    const NBUF: usize = 4;
    let mut bufs: Vec<Vec<u8>> = Vec::with_capacity(NBUF);
    let mut hdrs: Vec<WaveHdr> = Vec::with_capacity(NBUF);
    for _ in 0..NBUF {
        bufs.push(vec![0u8; FRAMES_PER_BUF * 2]);
    }
    for i in 0..NBUF {
        let b = bufs[i].as_mut_ptr();
        hdrs.push(WaveHdr {
            lp_data: b,
            dw_buffer_length: (FRAMES_PER_BUF * 2) as u32,
            dw_bytes_recorded: 0,
            dw_user: 0,
            dw_flags: 0,
            dw_loops: 0,
            lp_next: std::ptr::null_mut(),
            reserved: 0,
        });
    }
    for i in 0..NBUF {
        unsafe {
            let r1 = waveInPrepareHeader(hwi, &mut hdrs[i], std::mem::size_of::<WaveHdr>() as u32);
            let r2 = waveInAddBuffer(hwi, &mut hdrs[i], std::mem::size_of::<WaveHdr>() as u32);
            if r1 != 0 || r2 != 0 {
                eprintln!("lingxi-rec: prep/add[{}] rc={} {}", i, r1, r2);
            }
        }
    }
    let rs = unsafe { waveInStart(hwi) };
    if rs != 0 {
        eprintln!("lingxi-rec: waveInStart rc={rs}");
        std::process::exit(1);
    }

    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::with_capacity(64 * 1024, stdout.lock());
    let mut resampler = Resampler::new(native);

    loop {
        // 等任一缓冲完成事件（WIM_DATA → 事件置位）；超时继续轮（多缓冲）
        unsafe { WaitForSingleObject(ev, 50) };
        let mut progressed = false;
        for i in 0..NBUF {
            let (data, done) = {
                let h = &hdrs[i];
                (h.dw_bytes_recorded as usize, h.dw_flags & WHDR_DONE != 0)
            };
            if !done {
                continue;
            }
            progressed = true;
            if data > 0 {
                let samples: Vec<i16> = bufs[i][..data]
                    .chunks_exact(2)
                    .map(|c| i16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let out_samples = if native == RATE_OUT {
                    samples
                } else {
                    resampler.feed(&samples)
                };
                let mut bytes: Vec<u8> = Vec::with_capacity(out_samples.len() * 2);
                for s in out_samples {
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
                if out.write_all(&bytes).is_err() {
                    return; // 管道断开（父进程亡）
                }
                let _ = out.flush(); // 每 64ms 落盘，被杀最多丢最后一批
            }
            // 复用该缓冲：只清 recorded，dw_flags 保持（内含 WHDR_PREPARED，
            // 清掉会让 waveInAddBuffer 拒收 → 4 缓冲后断流，实测踩坑）。
            // 0 字节完成的缓冲同样重入队——不再入队的话 4 缓冲会被连续
            // 0 字节完成吃光 = 断流。
            hdrs[i].dw_bytes_recorded = 0;
            unsafe {
                let rr = waveInAddBuffer(hwi, &mut hdrs[i],
                                         std::mem::size_of::<WaveHdr>() as u32);
                if rr != 0 {
                    eprintln!("lingxi-rec: re-add rc={rr}");
                }
            }
        }
        if !progressed {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_first_block_no_panic_and_aligned() {
        let mut r = Resampler::new(48_000);
        // 首块 1024 帧：旧实现在此 split_off(1026) 越界 panic（48k 回退
        // 路径从未可用的真凶）
        let block: Vec<i16> = (0..1024).map(|i| ((i * 7) % 3000) as i16).collect();
        let out = r.feed(&block);
        assert_eq!(out.len(), 342, "0,3,…,1023 共 342 个抽取点");
        // 跨块对齐：下一输出点 = 全局采样 1026 = 第二块相对 2，盒式平均
        // (v2+v3+v4)/3
        let b2: Vec<i16> = (0..1024).map(|i| (1000 + i * 3) as i16).collect();
        let out2 = r.feed(&b2);
        assert_eq!(out2[0], (1006 + 1009 + 1012) / 3);
    }

    #[test]
    fn resampler_long_run_no_drift() {
        let mut r = Resampler::new(48_000);
        let mut total = 0usize;
        for _ in 0..10 {
            let block: Vec<i16> = (0..1024).map(|i| ((i * 11) % 3000) as i16).collect();
            total += r.feed(&block).len();
        }
        // 10240 个源采样按 1/3 抽取：输出点 0,3,…,10239 共 3414 个
        assert_eq!(total, 3414);
    }
}
