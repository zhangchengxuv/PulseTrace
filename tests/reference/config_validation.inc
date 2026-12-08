void validate_config(const Json &c) {
    for(const char *key:{"music_enabled","music_qq","music_netease"})if(!c.at(key).is_boolean())throw std::invalid_argument("Expected boolean music setting");
    if(!c.at("music_threshold_seconds").is_number_integer()||c.at("music_threshold_seconds")<1||c.at("music_threshold_seconds")>3600)throw std::invalid_argument("Invalid music threshold");
    for(const char *key:{"usage_enabled","usage_icons"})if(!c.at(key).is_boolean())throw std::invalid_argument("Expected boolean usage setting");
    for(const auto &[key,lo,hi]:{std::tuple{"usage_idle_seconds",15,3600},std::tuple{"usage_retention_days",1,365}})if(!c.at(key).is_number_integer()||c.at(key)<lo||c.at(key)>hi)throw std::invalid_argument("Invalid usage setting");
    if(!c.at("usage_exclusions").is_array()||c.at("usage_exclusions").size()>128)throw std::invalid_argument("Invalid usage exclusions");
    for(const auto &v:c.at("usage_exclusions"))if(!v.is_string()||v.get<std::string>().empty()||v.get<std::string>().size()>2048)throw std::invalid_argument("Invalid usage exclusion");
    for(const char *key:{"ranking_windows_enabled","ranking_mihomo_enabled","ranking_domains_enabled"})if(!c.at(key).is_boolean())throw std::invalid_argument("Expected boolean ranking setting");
    if(!c.at("ranking_retention_days").is_number_integer()||c.at("ranking_retention_days")<1||c.at("ranking_retention_days")>365)throw std::invalid_argument("Invalid ranking retention");
    validate_controller(c.at("mihomo_controller").get<std::string>());
    const auto language=c.at("language").get<std::string>();if(language!="system"&&language!="zh-CN"&&language!="en-US")throw std::invalid_argument("Invalid interface language");
    if(!c.at("config_version").is_number_integer()||c.at("config_version")!=1)throw std::invalid_argument("Unsupported configuration version; original file preserved");
    const auto channel=c.at("update_channel").get<std::string>();if(channel!="stable"&&channel!="preview")throw std::invalid_argument("Invalid update channel");
    const auto source=c.at("update_source").get<std::string>();if(source!="auto"&&source!="github"&&source!="gitee")throw std::invalid_argument("Invalid update source");
    for(const auto &[key,lo,hi]:{std::tuple{"taskbar_font_size",8,12},std::tuple{"taskbar_precision",0,3},std::tuple{"taskbar_offset_x",-200,200},std::tuple{"taskbar_offset_y",-200,200}})if(!c.at(key).is_number_integer()||c.at(key)<lo||c.at(key)>hi)throw std::invalid_argument("Invalid taskbar style number");
    const auto font=c.at("taskbar_font").get<std::string>();if(font!="Segoe UI Variable Text"&&font!="Segoe UI"&&font!="Microsoft YaHei UI"&&font!="Consolas")throw std::invalid_argument("Unsupported taskbar font");
    const auto unit=c.at("taskbar_unit").get<std::string>();if(unit!="auto"&&unit!="bytes"&&unit!="kib"&&unit!="mib")throw std::invalid_argument("Invalid taskbar unit");
    for(const char *key:{"taskbar_upload_color","taskbar_download_color"}){const auto value=c.at(key).get<std::string>();if(value.size()!=7||value[0]!='#'||value.substr(1).find_first_not_of("0123456789abcdefABCDEF")!=std::string::npos)throw std::invalid_argument("Invalid taskbar color");}
    const auto mode=c.at("taskbar_mode").get<std::string>();if(mode!="embedded"&&mode!="floating"&&mode!="tray")throw std::invalid_argument("Invalid taskbar mode");
    const auto background=c.at("taskbar_background").get<std::string>();if(background!="transparent"&&background!="subtle")throw std::invalid_argument("Invalid taskbar background");
    if(!c.at("taskbar_monitor").is_number_integer()||c.at("taskbar_monitor")<0||c.at("taskbar_monitor")>32)throw std::invalid_argument("Invalid taskbar monitor");
    for(const char *key:{"close_to_tray","capture_on_launch","check_updates_on_start"})if(!c.at(key).is_boolean())throw std::invalid_argument("Expected boolean setting");
    if(!c.at("campus_enabled").is_boolean())throw std::invalid_argument("Expected boolean campus setting");
    validate_campus_alert_settings(c.at("campus_alerts"));
    if(!c.at("campus_traffic_radix").is_number_integer()||(c.at("campus_traffic_radix")!=1000&&c.at("campus_traffic_radix")!=1024))throw std::invalid_argument("Invalid campus traffic radix");
    if(!c.at("campus_linear_tariff").is_boolean())throw std::invalid_argument("Invalid campus tariff confirmation");
    if(c.at("campus_price_basis")!="school"&&c.at("campus_price_basis")!="legacy_bytes")throw std::invalid_argument("Invalid campus price basis");
    normalize_campus_portal_url(c.at("campus_portal_url").get<std::string>());
    if(!c.at("campus_allowed_origins").is_array()||c.at("campus_allowed_origins").size()>8)throw std::invalid_argument("Invalid campus allowed origins");
    for(const auto &origin:c.at("campus_allowed_origins")){
        if(!origin.is_string())throw std::invalid_argument("Campus allowed origin must be text");
        campus_origin(origin.get<std::string>());
    }
    if(!c.at("campus_refresh_minutes").is_number_integer()||c.at("campus_refresh_minutes")<5||c.at("campus_refresh_minutes")>1440)
        throw std::invalid_argument("Campus refresh interval must be 5..1440 minutes");
    if(!c.at("campus_unit_price").is_number()||!std::isfinite(c.at("campus_unit_price").get<double>())||
       c.at("campus_unit_price").get<double>()<0||c.at("campus_unit_price").get<double>()>1000)
        throw std::invalid_argument("Invalid campus unit price");
    if(c.value("campus_price_unit",std::string("GiB"))!="GB"&&c.value("campus_price_unit",std::string("GiB"))!="GiB")
        throw std::invalid_argument("Invalid campus price unit");
    const auto theme = c.at("theme").get<std::string>();
    if (theme != "light" && theme != "dark" && theme != "system")
        throw std::invalid_argument("Invalid theme");
    const auto &days = c.at("retention_days");
    const auto &seconds = c.at("flush_seconds");
    if (!days.is_number_integer() || days < 1 || days > 365 || !seconds.is_number_integer() || seconds < 5 ||
        seconds > 300)
        throw std::invalid_argument("Settings outside supported range");
    const auto interface = c.at("network_interface").get<std::string>();
    if (interface.size() > 32 ||
        !std::all_of(interface.begin(), interface.end(), [](char c) { return c >= '0' && c <= '9'; }))
        throw std::invalid_argument("Invalid interface identifier");
}
