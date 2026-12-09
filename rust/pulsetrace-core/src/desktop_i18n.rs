//! Native Windows UI strings and system language detection.
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

const LANG_CHINESE: u16 = 0x04;

static UI_CHINESE: AtomicBool = AtomicBool::new(true);

fn system_is_chinese() -> bool {
    // SAFETY: read-only user UI language query.
    let lang = unsafe { GetUserDefaultUILanguage() };
    (lang & 0x3FF) == LANG_CHINESE
}

pub(crate) fn init_language() {
    UI_CHINESE.store(system_is_chinese(), Ordering::Relaxed);
}

pub(crate) fn effective_language(preference: &str) -> &'static str {
    match preference {
        "zh-CN" => "zh-CN",
        "en-US" => "en-US",
        _ => {
            if system_is_chinese() {
                "zh-CN"
            } else {
                "en-US"
            }
        }
    }
}

pub(crate) fn set_ui_language(preference: &str) {
    UI_CHINESE.store(effective_language(preference) == "zh-CN", Ordering::Relaxed);
}

pub(crate) fn ui_text(key: &str) -> &'static str {
    let zh = UI_CHINESE.load(Ordering::Relaxed);
    match key {
        "tray.open" => {
            if zh {
                "打开 PulseTrace"
            } else {
                "Open PulseTrace"
            }
        }
        "tray.start" => {
            if zh {
                "开始监测"
            } else {
                "Start monitoring"
            }
        }
        "tray.pause" => {
            if zh {
                "暂停监测"
            } else {
                "Pause monitoring"
            }
        }
        "tray.today" => {
            if zh {
                "今日统计"
            } else {
                "Today’s statistics"
            }
        }
        "tray.settings" => {
            if zh {
                "设置"
            } else {
                "Settings"
            }
        }
        "tray.exit" => {
            if zh {
                "完全退出"
            } else {
                "Exit PulseTrace"
            }
        }
        "tray.paused" => {
            if zh {
                "PulseTrace · 监测已暂停"
            } else {
                "PulseTrace · Monitoring paused"
            }
        }
        "tray.active" => {
            if zh {
                "PulseTrace · 正在监测"
            } else {
                "PulseTrace · Monitoring"
            }
        }
        "tray.locked" => {
            if zh {
                "PulseTrace · 锁屏输入已暂停"
            } else {
                "PulseTrace · Input paused while locked"
            }
        }
        "native.save_failed" => {
            if zh {
                "PulseTrace 保存失败"
            } else {
                "PulseTrace could not save data"
            }
        }
        "native.save_prompt" => {
            if zh {
                "数据库保存失败。“取消”将保持程序运行并继续尝试保存；“确定”将退出，尚未可靠写入的数据可能丢失。已保存的恢复快照会在下次启动时重试。"
            } else {
                "Database save failed. Cancel keeps the app running and retrying. OK exits; data not durably saved may be lost. Published recovery snapshots will be retried on the next start."
            }
        }
        "native.data_title" => {
            if zh {
                "PulseTrace 数据目录"
            } else {
                "PulseTrace data directory"
            }
        }
        "native.data_prompt" => {
            if zh {
                "数据目录不可写。是否手动选择其他目录？不会自动写入其他位置。"
            } else {
                "The data directory is not writable. Choose another directory? No other location will be used automatically."
            }
        }
        "native.start_failed" => {
            if zh {
                "PulseTrace 启动失败"
            } else {
                "PulseTrace could not start"
            }
        }
        "native.ui_failed" => {
            if zh {
                "界面暂不可用。请从托盘重新打开，或查看诊断。"
            } else {
                "The interface is unavailable. Reopen it from the tray or check diagnostics."
            }
        }
        "cloud.confirm_notice" => {
            if zh {
                "确认在下次启动时用此备份恢复统计数据？当前数据将先自动备份，恢复后采集保持暂停。"
            } else {
                "Restore statistics from this backup on the next startup? Current data will be backed up first, and capture will remain paused after restoration."
            }
        }
        "campus.alert_title" => {
            if zh {
                "PulseTrace · 校园网提醒"
            } else {
                "PulseTrace · Campus alert"
            }
        }
        "campus.alert_low_free" => {
            if zh {
                "校园网免费剩余流量低于设定阈值。"
            } else {
                "Free campus data is below your threshold."
            }
        }
        "campus.alert_low_balance" => {
            if zh {
                "校园网账户余额低于设定阈值。"
            } else {
                "Your campus account balance is below your threshold."
            }
        }
        "campus.alert_both" => {
            if zh {
                "校园网免费剩余流量和账户余额均低于设定阈值。"
            } else {
                "Free campus data and account balance are below your thresholds."
            }
        }
        _ => "PulseTrace",
    }
}
