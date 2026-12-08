    config_ = {{"theme", "system"},       {"retention_days", 30},  {"flush_seconds", 30},
               {"network_interface", ""}, {"close_to_tray", true}, {"capture_on_launch", false},
               {"config_version",1},{"update_channel","stable"},{"update_source","auto"},{"check_updates_on_start",false},
               {"taskbar_font","Segoe UI Variable Text"},{"taskbar_font_size",10},{"taskbar_unit","auto"},{"taskbar_precision",1},{"taskbar_upload_color","#3498db"},{"taskbar_download_color","#8bc4ea"},{"taskbar_offset_x",0},{"taskbar_offset_y",0},{"taskbar_mode","embedded"},{"taskbar_monitor",0},{"taskbar_background","transparent"},{"language","system"},
               {"ranking_windows_enabled",false},{"ranking_mihomo_enabled",false},{"ranking_domains_enabled",false},{"ranking_retention_days",30},{"mihomo_controller",""},{"usage_enabled",true},{"usage_idle_seconds",120},{"usage_exclusions",Json::array()},{"usage_icons",true},{"usage_retention_days",30}};
    config_["music_enabled"]=false;config_["music_qq"]=true;config_["music_netease"]=true;config_["music_threshold_seconds"]=30;
    config_["campus_enabled"]=false;config_["campus_portal_url"]="";config_["campus_allowed_origins"]=Json::array();config_["campus_refresh_minutes"]=5;config_["campus_unit_price"]=0.0;config_["campus_price_unit"]="GiB";
    config_["campus_traffic_radix"]=1024;config_["campus_price_basis"]="school";config_["campus_linear_tariff"]=false;
    config_["campus_price_unit"]="GB";
    config_["campus_alerts"]={{"free_enabled",false},{"balance_enabled",false},{"free_gb",5.0},{"balance_cny",10.0}};
