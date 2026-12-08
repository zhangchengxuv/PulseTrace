#include "pulsetrace/statistics_buckets.hpp"
namespace pulsetrace {
StatisticsBuckets::StatisticsBuckets(int width,bool local){model_.call("init",{{"width",width},{"local",local}});}
StatisticsBuckets::StatisticsBuckets(int width,const DYNAMIC_TIME_ZONE_INFORMATION& zone){
 const auto date=[](const SYSTEMTIME& t){return Json::array({t.wYear,t.wMonth,t.wDayOfWeek,t.wDay,t.wHour,t.wMinute,t.wSecond,t.wMilliseconds});};
 Json key=Json::array();for(unsigned i=0;i<128&&zone.TimeZoneKeyName[i];++i)key.push_back(static_cast<std::uint16_t>(zone.TimeZoneKeyName[i]));
 model_.call("init",{{"width",width},{"local",true},{"zone",{{"bias",zone.Bias},{"standard_bias",zone.StandardBias},{"daylight_bias",zone.DaylightBias},{"standard_date",date(zone.StandardDate)},{"daylight_date",date(zone.DaylightDate)},{"key",key},{"disabled",zone.DynamicDaylightTimeDisabled!=0}}}});
}
std::int64_t StatisticsBuckets::start(std::int64_t minute){return model_.call("start",{{"minute",minute}}).get<std::int64_t>();}
}
