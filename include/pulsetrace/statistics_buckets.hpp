#pragma once
#include <cstdint>
#include <windows.h>
#include "pulsetrace/rust_json.hpp"

namespace pulsetrace {
// Statistics retain UTC minute keys. Local buckets return the UTC instant at
// the beginning of the corresponding civil day or occurrence of a civil hour.
class StatisticsBuckets {
  public:
    explicit StatisticsBuckets(int width, bool local);
    StatisticsBuckets(int width, const DYNAMIC_TIME_ZONE_INFORMATION &zone);
    std::int64_t start(std::int64_t minute);

  private:
    rust::Model model_{11};
};
}
