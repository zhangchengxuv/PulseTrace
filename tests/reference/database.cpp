#include "database.hpp"
#include "statistics_buckets.hpp"
#include <memory>
#include <fstream>
#include <sqlite3.h>
#include <stdexcept>
#include <string_view>
#include <windows.h>
#include <chrono>
namespace pulsetrace_database_reference { using namespace pulsetrace;
StatisticsBuckets::StatisticsBuckets(int width, bool local) : width_(width), local_(local && width > 1) {
    if (local_ && GetDynamicTimeZoneInformation(&zone_) == TIME_ZONE_ID_INVALID)
        throw std::runtime_error("Cannot determine statistics timezone");
}
StatisticsBuckets::StatisticsBuckets(int width, const DYNAMIC_TIME_ZONE_INFORMATION &zone)
    : width_(width), local_(width > 1), zone_(zone) {}
std::int64_t StatisticsBuckets::start(std::int64_t minute) {
    if (!local_)
        return minute / width_ * width_;
    if (minute >= first_ && minute < end_)
        return first_;
    const TIME_ZONE_INFORMATION fixed{zone_.Bias, {}, zone_.StandardDate, zone_.StandardBias,
                                      {}, zone_.DaylightDate, zone_.DaylightBias};
    const auto civil = [&](std::int64_t value) {
        ULARGE_INTEGER time{};
        time.QuadPart = (value * 60 + 11644473600LL) * 10000000ULL;
        const FILETIME file{time.LowPart, time.HighPart};
        SYSTEMTIME utc{}, local{};
        if (!FileTimeToSystemTime(&file, &utc) ||
            !(zone_.TimeZoneKeyName[0] ? SystemTimeToTzSpecificLocalTimeEx(&zone_, &utc, &local)
                                      : SystemTimeToTzSpecificLocalTime(&fixed, &utc, &local)))
            throw std::runtime_error("Cannot convert statistics timezone");
        return local;
    };
    const auto now = civil(minute);
    const auto nominal_hour = minute - now.wMinute;
    const auto same = [&](std::int64_t value) {
        const auto other = civil(value);
        return other.wYear == now.wYear && other.wMonth == now.wMonth && other.wDay == now.wDay &&
               (width_ == 1440 || (other.wHour == now.wHour && value - other.wMinute == nominal_hour));
    };
    // At a clock change, civil days may be shorter or longer, and a civil
    // hour may repeat or start partway through. Search for its actual edges.
    const auto boundary = [&](std::int64_t low, std::int64_t high, bool entering) {
        while (low < high) {
            const auto middle = low + (high - low) / 2;
            if (same(middle) == entering)
                high = middle;
            else
                low = middle + 1;
        }
        return low;
    };
    const int window = width_ == 1440 ? 2880 : 60;
    first_ = boundary(minute - window, minute, true);
    end_ = boundary(minute + 1, minute + window, false);
    return first_;
}
namespace {
void local_bucket(sqlite3_context *context, int, sqlite3_value **values) noexcept {
    try {
        const auto minute = sqlite3_value_int64(values[0]);
        auto *buckets = static_cast<StatisticsBuckets *>(sqlite3_get_auxdata(context, 1));
        if (buckets) {
            sqlite3_result_int64(context, buckets->start(minute));
        } else {
            auto fresh = std::make_unique<StatisticsBuckets>(sqlite3_value_int(values[1]), true);
            sqlite3_result_int64(context, fresh->start(minute));
            sqlite3_set_auxdata(context, 1, fresh.release(), [](void *ptr) {
                delete static_cast<StatisticsBuckets *>(ptr);
            });
        }
    } catch (const std::exception &error) {
        sqlite3_result_error(context, error.what(), -1);
    }
}
Json error_detail(sqlite3 *db,const char *phase,const char *sql,const std::string &path){
 const int extended=db?sqlite3_extended_errcode(db):SQLITE_CANTOPEN;
 const char *filename=db?sqlite3_db_filename(db,"main"):nullptr;
 return {{"path",!path.empty()?path:filename?filename:""},{"code",extended&255},{"extended_code",extended},
         {"phase",phase},{"sql",sql?sql:""},{"message",db?sqlite3_errmsg(db):"SQLite connection unavailable"}};
}
}
SQLiteError::SQLiteError(Json detail):std::runtime_error("SQLite "+detail.dump()),details_(std::move(detail)){}
SQLiteError::SQLiteError(sqlite3 *db,const char *phase,const char *sql,const std::string &path):SQLiteError(error_detail(db,phase,sql,path)){}
bool SQLiteError::transient()const noexcept {const int code=details_["code"].get<int>();return code==SQLITE_BUSY||code==SQLITE_LOCKED||code==SQLITE_IOERR||code==SQLITE_CANTOPEN||code==SQLITE_PROTOCOL;}

namespace {
struct Statement {
    sqlite3_stmt *p{};
    Statement(sqlite3 *db, const char *sql) {
        if (sqlite3_prepare_v2(db, sql, -1, &p, nullptr) != SQLITE_OK)
            throw SQLiteError(db,"prepare",sql);
    }
    ~Statement() { sqlite3_finalize(p); }
    int step(){const int rc=sqlite3_step(p);if(rc!=SQLITE_ROW&&rc!=SQLITE_DONE)throw SQLiteError(sqlite3_db_handle(p),"step",sqlite3_sql(p));return rc;}
};
void bind_text(sqlite3_stmt *p, int i, const std::string &s) {
    if(sqlite3_bind_text(p, i, s.c_str(), static_cast<int>(s.size()), SQLITE_TRANSIENT)!=SQLITE_OK)throw SQLiteError(sqlite3_db_handle(p),"bind",sqlite3_sql(p));
}
} // namespace
void DatabaseManager::exec(const char *sql) const {
    char *error{};
    if (sqlite3_exec(db_, sql, nullptr, nullptr, &error) != SQLITE_OK) {
        const std::string_view command(sql);const auto phase=command.starts_with("BEGIN")?"begin":command.starts_with("COMMIT")?"commit":command.starts_with("ROLLBACK")?"rollback":"exec";
        SQLiteError failure(db_,phase,sql);
        sqlite3_free(error);
        throw failure;
    }
}
DatabaseManager::DatabaseManager(const std::filesystem::path &file) {
    const auto utf8 = std::filesystem::absolute(file).lexically_normal().u8string();
    if (sqlite3_open_v2(reinterpret_cast<const char *>(utf8.c_str()), &db_,
                        SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX,
                        nullptr) != SQLITE_OK) {
        SQLiteError e(db_,"open","",std::string(utf8.begin(),utf8.end()));
        if (db_)
            sqlite3_close(db_);
        db_ = nullptr;
        throw e;
    }
    try {
        sqlite3_extended_result_codes(db_,1);
        sqlite3_busy_timeout(db_, 2000);
        if (sqlite3_create_function_v2(db_, "stats_local_bucket", 2, SQLITE_UTF8 | SQLITE_DIRECTONLY,
                                       nullptr, local_bucket, nullptr, nullptr, nullptr) != SQLITE_OK)
            throw SQLiteError(db_, "register statistics bucket");
        int from=0;
        {Statement version(db_, "PRAGMA user_version");if(version.step()!=SQLITE_ROW)throw std::runtime_error("Cannot read database schema");from=sqlite3_column_int(version.p,0);}
        if(from>supported_schema||from<0)throw std::runtime_error("Database schema is newer than supported; update PulseTrace or restore a compatible backup. Original database preserved.");
        migration_={{"from",from},{"to",supported_schema},{"status",from==supported_schema?"current":"created"},{"backup",""}};
        if(from<supported_schema){
            bool populated=false;{Statement tables(db_,"SELECT count(*) FROM sqlite_schema WHERE type='table'");populated=tables.step()==SQLITE_ROW&&sqlite3_column_int(tables.p,0)>0;}
            if(populated){const auto stamp=std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch()).count();
                const auto dest=file.parent_path()/"backups"/(file.filename().string()+".pre-v"+std::to_string(from)+"-"+std::to_string(stamp)+".sqlite3");
                backup(dest);const auto path=dest.generic_u8string();migration_["backup"]=std::string(path.begin(),path.end());migration_["status"]="migrated";}
            exec("BEGIN IMMEDIATE");
            try{
                if(from<1)exec("CREATE TABLE IF NOT EXISTS counts(session TEXT NOT NULL,minute INTEGER NOT NULL,module TEXT NOT NULL,metric TEXT NOT NULL,value INTEGER NOT NULL,PRIMARY KEY(session,minute,module,metric)) WITHOUT ROWID;CREATE INDEX IF NOT EXISTS counts_range ON counts(minute,module);PRAGMA user_version=1;");
                if(from<2)exec("CREATE TABLE IF NOT EXISTS network_events(session TEXT NOT NULL,sequence INTEGER NOT NULL,observed_ms INTEGER NOT NULL,kind TEXT NOT NULL,interface_id TEXT NOT NULL,name TEXT NOT NULL,PRIMARY KEY(session,sequence)) WITHOUT ROWID;CREATE INDEX IF NOT EXISTS network_events_range ON network_events(observed_ms);PRAGMA user_version=2;");
                // Some early schema-v2 fixtures contain counts only. Preserve them and add the missing v2 table.
                exec("CREATE TABLE IF NOT EXISTS network_events(session TEXT NOT NULL,sequence INTEGER NOT NULL,observed_ms INTEGER NOT NULL,kind TEXT NOT NULL,interface_id TEXT NOT NULL,name TEXT NOT NULL,PRIMARY KEY(session,sequence)) WITHOUT ROWID;CREATE INDEX IF NOT EXISTS network_events_range ON network_events(observed_ms);");
                if(from<3)exec("CREATE TABLE IF NOT EXISTS protocol_samples(session TEXT NOT NULL,minute INTEGER NOT NULL,interface_id TEXT NOT NULL,source TEXT NOT NULL,basis TEXT NOT NULL,quality TEXT NOT NULL,ipv4_up INTEGER NOT NULL,ipv4_down INTEGER NOT NULL,ipv6_up INTEGER NOT NULL,ipv6_down INTEGER NOT NULL,accepted INTEGER NOT NULL,rejected INTEGER NOT NULL,unsupported INTEGER NOT NULL,events_lost INTEGER NOT NULL,buffers_lost INTEGER NOT NULL,PRIMARY KEY(session,minute,interface_id,source,basis)) WITHOUT ROWID;CREATE INDEX IF NOT EXISTS protocol_samples_range ON protocol_samples(minute,interface_id);PRAGMA user_version=3;");
                if(from<4)exec("CREATE TABLE traffic_rankings(session TEXT NOT NULL,minute INTEGER NOT NULL,source TEXT NOT NULL,kind TEXT NOT NULL,identity TEXT NOT NULL,family INTEGER NOT NULL,name TEXT NOT NULL,path TEXT NOT NULL,attribution TEXT NOT NULL,upload INTEGER NOT NULL,download INTEGER NOT NULL,quality INTEGER NOT NULL,PRIMARY KEY(session,minute,source,kind,identity,family)) WITHOUT ROWID;CREATE INDEX traffic_rankings_range ON traffic_rankings(minute,source,kind);PRAGMA user_version=4;");
                if(from<5)exec("CREATE TABLE app_usage(session TEXT NOT NULL,minute INTEGER NOT NULL,identity TEXT NOT NULL,name TEXT NOT NULL,path TEXT NOT NULL,foreground_ms INTEGER NOT NULL CHECK(foreground_ms>=0 AND foreground_ms<=60000),active_ms INTEGER NOT NULL CHECK(active_ms>=0 AND active_ms<=foreground_ms),PRIMARY KEY(session,minute,identity)) WITHOUT ROWID;CREATE INDEX app_usage_range ON app_usage(minute,identity);CREATE INDEX app_usage_identity ON app_usage(identity,minute);PRAGMA user_version=5;");
                if(from<6)exec("CREATE TABLE persistence_receipts(session TEXT PRIMARY KEY,revision INTEGER NOT NULL) WITHOUT ROWID;PRAGMA user_version=6;");
                if(from<7)exec("CREATE TABLE campus_snapshots(observed_ms INTEGER PRIMARY KEY,portal_origin TEXT NOT NULL,portal_url TEXT NOT NULL,balance REAL,used_bytes INTEGER,remaining_bytes INTEGER,quota_bytes INTEGER,fee REAL,cycle_text TEXT NOT NULL,quality TEXT NOT NULL,confidence REAL NOT NULL,details_json TEXT NOT NULL);CREATE INDEX campus_snapshots_origin_time ON campus_snapshots(portal_origin,observed_ms);PRAGMA user_version=7;");
                if(from<8)exec("ALTER TABLE campus_snapshots ADD COLUMN measurement_json TEXT NOT NULL DEFAULT '{}';PRAGMA user_version=8;");
                if(from<9)exec("CREATE TABLE IF NOT EXISTS music_minutes(session TEXT NOT NULL,minute INTEGER NOT NULL,player TEXT NOT NULL,identity TEXT NOT NULL,title TEXT NOT NULL,artist TEXT NOT NULL,album TEXT NOT NULL,duration_ms INTEGER NOT NULL,played_ms INTEGER NOT NULL CHECK(played_ms>=0),plays INTEGER NOT NULL CHECK(plays>=0),identity_version INTEGER NOT NULL,PRIMARY KEY(session,minute,player,identity)) WITHOUT ROWID;CREATE INDEX IF NOT EXISTS music_minutes_range ON music_minutes(minute,player);PRAGMA user_version=9;");
                {Statement music(db_,"SELECT identity,played_ms,plays FROM music_minutes LIMIT 0");}
                {Statement c(db_,"SELECT session,minute,module,metric,value FROM counts LIMIT 0");Statement n(db_,"SELECT session,sequence,observed_ms,kind,interface_id,name FROM network_events LIMIT 0");Statement p(db_,"SELECT session,minute,interface_id,source,basis,quality,ipv4_up,ipv4_down,ipv6_up,ipv6_down,accepted,rejected,unsupported,events_lost,buffers_lost FROM protocol_samples LIMIT 0");Statement r(db_,"SELECT identity,upload,download,quality FROM traffic_rankings LIMIT 0");Statement u(db_,"SELECT identity,foreground_ms,active_ms FROM app_usage LIMIT 0");Statement j(db_,"SELECT session,revision FROM persistence_receipts LIMIT 0");Statement cs(db_,"SELECT observed_ms,portal_origin,portal_url,quality,confidence,measurement_json FROM campus_snapshots LIMIT 0");}
                {Statement check(db_,"PRAGMA quick_check");if(check.step()!=SQLITE_ROW||std::string(reinterpret_cast<const char *>(sqlite3_column_text(check.p,0)))!="ok")throw std::runtime_error("Migration integrity check failed");}
                exec("COMMIT");
                std::ofstream receipt(std::filesystem::path(file.wstring()+L".migration.json"));receipt<<migration_.dump(2);
            }catch(...){sqlite3_exec(db_,"ROLLBACK",nullptr,nullptr,nullptr);std::ofstream log(file.parent_path()/"migration-errors.log",std::ios::app);log<<"Schema migration rolled back from v"<<from<<"; compatible backup retained\n";throw;}
        }
        if(from==supported_schema){try{std::ifstream in(std::filesystem::path(file.wstring()+L".migration.json"));Json previous;if(in>>previous)migration_["previous"]=std::move(previous);}catch(...) {}}
        exec("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=256;");
        Statement check(db_, "PRAGMA quick_check");
        if (check.step() != SQLITE_ROW ||
            std::string(reinterpret_cast<const char *>(sqlite3_column_text(check.p, 0))) != "ok")
            throw std::runtime_error("Database integrity check failed; original file preserved");
    } catch (...) {
        sqlite3_close(db_);
        db_ = nullptr;
        throw;
    }
}
DatabaseManager::~DatabaseManager() {
    if (db_)
        sqlite3_close(db_);
}
void DatabaseManager::backup(const std::filesystem::path &destination) const {
    std::filesystem::create_directories(destination.parent_path());
    HANDLE reserved=CreateFileW(destination.c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);
    if(reserved==INVALID_HANDLE_VALUE)throw std::runtime_error("Backup destination exists or is not writable");CloseHandle(reserved);
    sqlite3 *target=nullptr;const auto name=destination.u8string();
    try{
        if(sqlite3_open_v2(reinterpret_cast<const char *>(name.c_str()),&target,SQLITE_OPEN_READWRITE,nullptr)!=SQLITE_OK)throw std::runtime_error("Cannot open backup destination");
        auto *b=sqlite3_backup_init(target,"main",db_,"main");if(!b)throw std::runtime_error("Cannot begin SQLite online backup");
        int rc=SQLITE_OK;const auto deadline=GetTickCount64()+10000;
        do{rc=sqlite3_backup_step(b,256);if(rc==SQLITE_BUSY||rc==SQLITE_LOCKED)Sleep(20);}while((rc==SQLITE_OK||rc==SQLITE_BUSY||rc==SQLITE_LOCKED)&&GetTickCount64()<deadline);
        const int finish=sqlite3_backup_finish(b);if(rc!=SQLITE_DONE||finish!=SQLITE_OK)throw std::runtime_error("SQLite backup interrupted or storage unavailable");
        {Statement check(target,"PRAGMA quick_check");if(check.step()!=SQLITE_ROW||std::string(reinterpret_cast<const char *>(sqlite3_column_text(check.p,0)))!="ok")throw std::runtime_error("Backup integrity check failed");}
        sqlite3_close(target);target=nullptr;
    }catch(...){if(target)sqlite3_close(target);std::filesystem::remove(destination);throw;}
}
void DatabaseManager::backup_file(const std::filesystem::path &source,const std::filesystem::path &destination){
    DatabaseManager snapshot(ReadOnlyTag{}); // Private read-only connection: no migration or PRAGMA writes.
    const auto name=source.u8string();if(sqlite3_open_v2(reinterpret_cast<const char *>(name.c_str()),&snapshot.db_,SQLITE_OPEN_READONLY,nullptr)!=SQLITE_OK)throw std::runtime_error("Cannot open backup source read-only");
    sqlite3_busy_timeout(snapshot.db_,2000);snapshot.backup(destination);
}
void DatabaseManager::save(const std::string &session, const Json &rows, const Json &events) {
    if(!batch_)exec("BEGIN IMMEDIATE");
    try {
        Statement s(db_, "INSERT INTO counts VALUES(?,?,?,?,?) ON CONFLICT(session,minute,module,metric) DO "
                         "UPDATE SET value=excluded.value");
        Statement ip(db_, "INSERT INTO protocol_samples VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON "
                          "CONFLICT(session,minute,interface_id,source,basis) DO UPDATE SET "
                          "quality=excluded.quality,ipv4_up=excluded.ipv4_up,ipv4_down=excluded.ipv4_down,"
                          "ipv6_up=excluded.ipv6_up,ipv6_down=excluded.ipv6_down,accepted=excluded.accepted,"
                          "rejected=excluded.rejected,unsupported=excluded.unsupported,events_lost=excluded."
                          "events_lost,buffers_lost=excluded.buffers_lost");
        for (const auto &row : rows) {
            bind_text(s.p, 1, session);
            sqlite3_bind_int64(s.p, 2, row.at("minute").get<std::int64_t>());
            bind_text(s.p, 3, row.at("module").get<std::string>());
            bind_text(s.p, 4, row.at("metric").get<std::string>());
            sqlite3_bind_int64(s.p, 5, row.at("value").get<std::int64_t>());
            if (s.step() != SQLITE_DONE)
                throw SQLiteError(db_,"step",sqlite3_sql(s.p));
            sqlite3_reset(s.p);
            sqlite3_clear_bindings(s.p);
            if (row.contains("ip_record")) {
                const auto &r = row.at("ip_record");
                bind_text(ip.p, 1, session);
                sqlite3_bind_int64(ip.p, 2, r.at("minute").get<std::int64_t>());
                int column = 3;
                for (const auto *k : {"interface_id", "source", "basis", "quality"})
                    bind_text(ip.p, column++, r.at(k).get<std::string>());
                for (const auto *k : {"ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down", "accepted", "rejected",
                                      "unsupported", "events_lost", "buffers_lost"})
                    sqlite3_bind_int64(ip.p, column++, r.at(k).get<std::int64_t>());
                if (ip.step() != SQLITE_DONE)
                    throw SQLiteError(db_,"step",sqlite3_sql(ip.p));
                sqlite3_reset(ip.p);
                sqlite3_clear_bindings(ip.p);
            }
        }
        Statement event(db_, "INSERT OR IGNORE INTO network_events VALUES(?,?,?,?,?,?)");
        for (const auto &row : events) {
            bind_text(event.p, 1, session);
            sqlite3_bind_int64(event.p, 2, row.at("sequence").get<std::int64_t>());
            sqlite3_bind_int64(event.p, 3, row.at("observed_ms").get<std::int64_t>());
            bind_text(event.p, 4, row.at("kind"));
            bind_text(event.p, 5, row.at("interface_id"));
            bind_text(event.p, 6, row.at("name"));
            if (event.step() != SQLITE_DONE)
                throw SQLiteError(db_,"step",sqlite3_sql(event.p));
            sqlite3_reset(event.p);
            sqlite3_clear_bindings(event.p);
        }
        if(!batch_)exec("COMMIT");
    } catch (...) {
        if(!batch_)sqlite3_exec(db_,"ROLLBACK",nullptr,nullptr,nullptr);
        throw;
    }
}
bool DatabaseManager::save_batch(const Json &batch){
 const auto session=batch.at("session").get<std::string>();const auto revision=batch.at("revision").get<std::int64_t>();
 if(revision<1)throw std::invalid_argument("Invalid persistence revision");
 exec("BEGIN IMMEDIATE");batch_=true;
 try{
  Statement receipt(db_,"SELECT revision FROM persistence_receipts WHERE session=?");bind_text(receipt.p,1,session);
  const auto rc=receipt.step();if(rc!=SQLITE_ROW&&rc!=SQLITE_DONE)throw SQLiteError(db_,"receipt",sqlite3_sql(receipt.p));
  if(rc==SQLITE_ROW&&sqlite3_column_int64(receipt.p,0)>=revision){sqlite3_reset(receipt.p);exec("COMMIT");batch_=false;return false;}
  sqlite3_reset(receipt.p);
  save(session,batch.at("rows"),batch.at("events"));save_usage(session,batch.at("usage"));save_rankings(session,batch.at("rankings"));if(batch.contains("music"))save_music(session,batch.at("music"));
  Statement update(db_,"INSERT INTO persistence_receipts VALUES(?,?) ON CONFLICT(session) DO UPDATE SET revision=excluded.revision");bind_text(update.p,1,session);sqlite3_bind_int64(update.p,2,revision);
  if(update.step()!=SQLITE_DONE)throw SQLiteError(db_,"receipt",sqlite3_sql(update.p));
  exec("COMMIT");batch_=false;return true;
 }catch(...){batch_=false;sqlite3_exec(db_,"ROLLBACK",nullptr,nullptr,nullptr);throw;}
}
Json DatabaseManager::history_bounds() const {
    Statement s(db_, "SELECT MIN(m) FROM (SELECT MIN(minute) m FROM counts UNION ALL SELECT MIN(minute) FROM protocol_samples UNION ALL SELECT MIN(minute) FROM app_usage UNION ALL SELECT MIN(minute) FROM traffic_rankings UNION ALL SELECT MIN(minute) FROM music_minutes)");
    if(s.step()!=SQLITE_ROW)throw SQLiteError(db_,"step");
    return {{"first_minute",sqlite3_column_type(s.p,0)==SQLITE_NULL?Json(nullptr):Json(sqlite3_column_int64(s.p,0))}};
}
Json DatabaseManager::query(std::int64_t from, std::int64_t to, int bucket,
                            const std::string &exclude_session, std::int64_t exclude_from, bool local) const {
    if (from < 0 || to <= from || (bucket != 1 && bucket != 60 && bucket != 1440) || to > 4223371680LL || (from != 0 && to - from > 527040))
        throw std::invalid_argument("Invalid minute range (maximum 366 days) or bucket");
    Statement s(db_, "SELECT CASE WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,"
                     "module,metric,SUM(value) FROM counts WHERE minute>=? AND minute<? "
                     "AND NOT(session=? AND minute>=?) GROUP BY 1,module,metric ORDER BY 1,module,metric");
    sqlite3_bind_int(s.p, 1, bucket);
    sqlite3_bind_int(s.p, 2, local && bucket > 1);
    sqlite3_bind_int64(s.p, 3, from);
    sqlite3_bind_int64(s.p, 4, to);
    bind_text(s.p, 5, exclude_session);
    sqlite3_bind_int64(s.p, 6, exclude_from);
    Json rows = Json::array();
    int result{};
    while ((result = s.step()) == SQLITE_ROW) {
        rows.push_back({{"minute", sqlite3_column_int64(s.p, 0)},
                        {"module", reinterpret_cast<const char *>(sqlite3_column_text(s.p, 1))},
                        {"metric", reinterpret_cast<const char *>(sqlite3_column_text(s.p, 2))},
                        {"value", sqlite3_column_int64(s.p, 3)}});
        if (rows.size() > 100000)
            throw std::runtime_error("Result too large; choose hour/day aggregation");
    }
    if (result != SQLITE_DONE)
        throw SQLiteError(db_,"step");
    return rows;
}
void ActivityCounts::add(const std::string &module, const std::string &metric, std::int64_t value) {
    std::optional<std::int64_t> *total = nullptr;
    if (module == "keyboard")
        total = &keyboard;
    else if (module == "coverage" && metric == "observed_ms")
        total = &coverage;
    else if (module == "network" && (metric == "interface_upload_bytes" || metric == "interface_download_bytes"))
        total = &network;
    else if (module == "mouse") {
        if (metric == "left" || metric == "right" || metric == "middle" || metric == "mouse4" || metric == "mouse5")
            total = &mouse;
        else if (metric == "wheel_up_events" || metric == "wheel_down_events")
            total = &wheel;
    }
    if (total)
        *total = total->value_or(0) + value;
}
std::map<std::int64_t, ActivityCounts> DatabaseManager::activity_counts(
    std::int64_t from, std::int64_t to, int bucket, bool local, const std::string &exclude, std::int64_t floor) const {
    if (bucket != 0 && bucket != 1 && bucket != 60 && bucket != 1440)
        throw std::invalid_argument("Invalid activity bucket");
    std::string sql = R"SQL(
        SELECT CASE WHEN ?1=0 THEN 0 WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,
               SUM(CASE WHEN module='keyboard' THEN value END),
               SUM(CASE WHEN module='mouse' AND metric IN ('left','right','middle','mouse4','mouse5') THEN value END),
               SUM(CASE WHEN module='mouse' AND metric IN ('wheel_up_events','wheel_down_events') THEN value END),
               SUM(CASE WHEN module='coverage' AND metric='observed_ms' THEN value END),
               SUM(CASE WHEN module='network' AND metric IN ('interface_upload_bytes','interface_download_bytes') THEN value END)
          FROM counts
         WHERE minute>=?3 AND minute<?4 AND NOT(session=?5 AND minute>=?6)
           AND module IN ('keyboard','mouse','coverage','network')
    )SQL";
    if (bucket)
        sql += " GROUP BY 1";
    Statement s(db_, sql.c_str());
    sqlite3_bind_int(s.p, 1, bucket);
    sqlite3_bind_int(s.p, 2, local && bucket > 1);
    sqlite3_bind_int64(s.p, 3, from);
    sqlite3_bind_int64(s.p, 4, to);
    bind_text(s.p, 5, exclude);
    sqlite3_bind_int64(s.p, 6, floor);
    std::map<std::int64_t, ActivityCounts> result;
    while (s.step() == SQLITE_ROW) {
        const auto value = [&](int column) -> std::optional<std::int64_t> {
            if (sqlite3_column_type(s.p, column) == SQLITE_NULL)
                return std::nullopt;
            return sqlite3_column_int64(s.p, column);
        };
        result.emplace(sqlite3_column_int64(s.p, 0), ActivityCounts{value(1), value(2), value(3), value(4), value(5)});
    }
    return result;
}
std::map<std::int64_t, std::int64_t> DatabaseManager::activity_duration(
    std::int64_t from, std::int64_t to, bool music, bool local, const std::string &exclude, std::int64_t floor) const {
    // Select between fixed aggregate tables. Bind the range to keep their minute
    // indexes usable before computing the civil day for each matching row.
    const auto *sql = music
        ? "SELECT CASE WHEN ?1 THEN stats_local_bucket(minute,1440) ELSE (minute/1440)*1440 END,SUM(played_ms) "
         "FROM music_minutes WHERE minute>=?2 AND minute<?3 AND NOT(session=?4 AND minute>=?5) GROUP BY 1"
        : "SELECT CASE WHEN ?1 THEN stats_local_bucket(minute,1440) ELSE (minute/1440)*1440 END,SUM(active_ms) "
         "FROM app_usage WHERE minute>=?2 AND minute<?3 AND NOT(session=?4 AND minute>=?5) GROUP BY 1";
    Statement s(db_, sql);
    sqlite3_bind_int(s.p, 1, local);
    sqlite3_bind_int64(s.p, 2, from);
    sqlite3_bind_int64(s.p, 3, to);
    bind_text(s.p, 4, exclude);
    sqlite3_bind_int64(s.p, 5, floor);
    std::map<std::int64_t, std::int64_t> result;
    while (s.step() == SQLITE_ROW)
        result.emplace(sqlite3_column_int64(s.p, 0), sqlite3_column_int64(s.p, 1));
    return result;
}
void DatabaseManager::prune(std::int64_t cutoff) {
    Statement ip(db_, "DELETE FROM protocol_samples WHERE minute<?");
    sqlite3_bind_int64(ip.p, 1, cutoff);
    if (ip.step() != SQLITE_DONE)
        throw SQLiteError(db_,"step");
    Statement s(db_, "DELETE FROM counts WHERE minute<?");
    sqlite3_bind_int64(s.p, 1, cutoff);
    if (s.step() != SQLITE_DONE)
        throw SQLiteError(db_,"step");
    Statement e(db_, "DELETE FROM network_events WHERE observed_ms<?");
    sqlite3_bind_int64(e.p, 1, cutoff * 60000);
    if (e.step() != SQLITE_DONE)
        throw SQLiteError(db_,"step");
    Statement campus(db_, "DELETE FROM campus_snapshots WHERE observed_ms<?");
    sqlite3_bind_int64(campus.p, 1, cutoff * 60000);
    if (campus.step() != SQLITE_DONE)
        throw SQLiteError(db_,"step");
}
void DatabaseManager::clear(const std::vector<std::string> &pending_sessions){
 exec("BEGIN IMMEDIATE");try{
  Statement tombstone(db_,"INSERT INTO persistence_receipts VALUES(?,9223372036854775807) ON CONFLICT(session) DO UPDATE SET revision=excluded.revision");
  for(const auto &session:pending_sessions){bind_text(tombstone.p,1,session);if(tombstone.step()!=SQLITE_DONE)throw SQLiteError(db_,"clear",sqlite3_sql(tombstone.p));sqlite3_reset(tombstone.p);}
  exec("DELETE FROM music_minutes;DELETE FROM counts;DELETE FROM app_usage;DELETE FROM network_events;DELETE FROM protocol_samples;DELETE FROM traffic_rankings;DELETE FROM campus_snapshots;COMMIT;");
 }catch(...){sqlite3_exec(db_,"ROLLBACK",nullptr,nullptr,nullptr);throw;}
}
Json DatabaseManager::traffic_summary(std::int64_t from,std::int64_t to) const {
    Json out = {{"upload_bytes", 0}, {"download_bytes", 0}, {"has_totals", false},
                {"ipv4_up", 0}, {"ipv4_down", 0}, {"ipv6_up", 0}, {"ipv6_down", 0},
                {"accepted", 0}, {"rejected", 0}, {"unsupported", 0},
                {"events_lost", 0}, {"buffers_lost", 0}, {"has_ip", false},
                {"quality", "no_data"}, {"reference_validated", false},
                {"total_basis", "selected_interface_octets"}, {"ip_basis", "validated_ip_packet_lengths"}};
    Statement s(db_, "SELECT metric,SUM(value),COUNT(DISTINCT minute) FROM counts WHERE minute>=? AND minute<? AND module='network' AND "
                     "metric IN ('interface_upload_bytes','interface_download_bytes') GROUP BY metric");
    sqlite3_bind_int64(s.p,1,from);sqlite3_bind_int64(s.p,2,to);
    out["observed_minutes"]=0;int rc;
    while ((rc = s.step()) == SQLITE_ROW) {
        const std::string metric = reinterpret_cast<const char *>(sqlite3_column_text(s.p, 0));
        out[metric == "interface_upload_bytes" ? "upload_bytes" : "download_bytes"] = sqlite3_column_int64(s.p, 1);
        out["has_totals"] = true;out["observed_minutes"]=std::max(out["observed_minutes"].get<std::int64_t>(),sqlite3_column_int64(s.p,2));
    }
    if (rc != SQLITE_DONE) throw SQLiteError(db_,"step");
    Statement ip(db_, "SELECT COALESCE(SUM(ipv4_up),0),COALESCE(SUM(ipv4_down),0),"
                      "COALESCE(SUM(ipv6_up),0),COALESCE(SUM(ipv6_down),0),COALESCE(SUM(accepted),0),"
                      "COALESCE(SUM(rejected),0),COALESCE(SUM(unsupported),0),COALESCE(MAX(events_lost),0),"
                      "COALESCE(MAX(buffers_lost),0),COALESCE(MAX(quality='incomplete_observation'),0),COUNT(DISTINCT minute),COUNT(DISTINCT CASE WHEN accepted>0 THEN source||char(31)||basis END),MAX(CASE WHEN accepted>0 THEN source END),MAX(CASE WHEN accepted>0 THEN basis END) FROM protocol_samples WHERE minute>=? AND minute<?");
    sqlite3_bind_int64(ip.p,1,from);sqlite3_bind_int64(ip.p,2,to);
    if (ip.step() != SQLITE_ROW) throw SQLiteError(db_,"step");
    int col=0;
    for (const char *key : {"ipv4_up","ipv4_down","ipv6_up","ipv6_down","accepted","rejected","unsupported","events_lost","buffers_lost"})
        out[key] = sqlite3_column_int64(ip.p, col++);
    out["has_ip"] = out["accepted"].get<std::int64_t>() > 0;
    out["quality"] = sqlite3_column_int(ip.p, 9) ? "incomplete_observation" :
                       out["has_ip"].get<bool>() ? "observed_unverified_reference" : "no_data";
    out["ip_minutes"]=sqlite3_column_int64(ip.p,10);
    out["basis_count"]=sqlite3_column_int(ip.p,11);
    for(const auto &[key,column]:{std::pair{"source",12},std::pair{"basis",13}})out[key]=sqlite3_column_type(ip.p,column)==SQLITE_NULL?"":reinterpret_cast<const char*>(sqlite3_column_text(ip.p,column));
    if (out["has_ip"].get<bool>() &&
        (out["basis_count"] != 1 || out["source"] == "" || out["basis"] == "")) {
        out["has_ip"] = false;
        out["quality"] = "incomparable_bases";
        for (const char *key : {"ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down"}) out[key] = nullptr;
    }
    return out;
}
void DatabaseManager::visit_traffic(const std::function<void(const std::string &, const Json &)> &visitor) const {
    // Stream startup recovery in bounded batches; absolute UPSERTs make retries safe.
    Statement s(db_, "SELECT session,minute,module,metric,value FROM counts WHERE "
                     "(module='network' AND (metric IN ('interface_upload_bytes','interface_download_bytes') "
                     "OR metric LIKE 'bytes/%')) ORDER BY session,minute");
    Json rows=Json::array(); std::string session; int rc;
    while ((rc=s.step())==SQLITE_ROW) {
        const std::string next=reinterpret_cast<const char *>(sqlite3_column_text(s.p,0));
        if (!rows.empty() && (next!=session || rows.size()>=4096)) {visitor(session,rows); rows=Json::array();}
        session=next;
        rows.push_back({{"minute",sqlite3_column_int64(s.p,1)}, {"module",reinterpret_cast<const char *>(sqlite3_column_text(s.p,2))},
                        {"metric",reinterpret_cast<const char *>(sqlite3_column_text(s.p,3))}, {"value",sqlite3_column_int64(s.p,4)}});
    }
    if(rc!=SQLITE_DONE)throw SQLiteError(db_,"step");
    if(!rows.empty())visitor(session,rows);
    Statement p(db_, "SELECT session,minute,interface_id,source,basis,quality,ipv4_up,ipv4_down,ipv6_up,ipv6_down,accepted,rejected,unsupported,events_lost,buffers_lost FROM protocol_samples ORDER BY session,minute");
    rows=Json::array();session.clear();
    while((rc=p.step())==SQLITE_ROW){
        const std::string next=reinterpret_cast<const char *>(sqlite3_column_text(p.p,0));
        if(!rows.empty()&&(next!=session||rows.size()>=1024)){visitor(session,rows);rows=Json::array();}
        session=next;Json r={{"minute",sqlite3_column_int64(p.p,1)}};int c=2;
        for(const char *key:{"interface_id","source","basis","quality"})r[key]=reinterpret_cast<const char *>(sqlite3_column_text(p.p,c++));
        for(const char *key:{"ipv4_up","ipv4_down","ipv6_up","ipv6_down","accepted","rejected","unsupported","events_lost","buffers_lost"})r[key]=sqlite3_column_int64(p.p,c++);
        rows.push_back({{"minute",r["minute"]},{"module","network_ip"},{"metric",r["interface_id"].get<std::string>()+"/quality_state"},{"value",r["rejected"]},{"ip_record",r}});
    }
    if(rc!=SQLITE_DONE)throw SQLiteError(db_,"step");
    if(!rows.empty())visitor(session,rows);
}
Json DatabaseManager::network_events(std::int64_t from, std::int64_t to) const {
    Statement s(db_, "SELECT observed_ms,kind,interface_id,name FROM network_events WHERE observed_ms>=? AND "
                     "observed_ms<? ORDER BY observed_ms DESC LIMIT 500");
    sqlite3_bind_int64(s.p, 1, from * 60000);
    sqlite3_bind_int64(s.p, 2, to * 60000);
    Json events = Json::array();
    int result{};
    while ((result = s.step()) == SQLITE_ROW)
        events.push_back({{"observed_ms", sqlite3_column_int64(s.p, 0)},
                          {"kind", reinterpret_cast<const char *>(sqlite3_column_text(s.p, 1))},
                          {"interface_id", reinterpret_cast<const char *>(sqlite3_column_text(s.p, 2))},
                          {"name", reinterpret_cast<const char *>(sqlite3_column_text(s.p, 3))}});
    if (result != SQLITE_DONE)
        throw SQLiteError(db_,"step");
    return events;
}
Json DatabaseManager::protocol_samples(std::int64_t from, std::int64_t to, int bucket,
                                       const std::string &exclude, std::int64_t floor, bool local) const {
    if (from < 0 || to <= from || to > 4223371680LL || (from != 0 && to - from > 527040) || (bucket != 1 && bucket != 60 && bucket != 1440))
        throw std::invalid_argument("Invalid protocol range");
    Statement s(
        db_,
        "SELECT CASE WHEN ?2 THEN stats_local_bucket(minute,?1) ELSE (minute/?1)*?1 END,"
        "interface_id,source,basis,CASE WHEN MAX(quality='incomplete_observation') THEN "
        "'incomplete_observation' ELSE 'observed_unverified_reference' "
        "END,SUM(ipv4_up),SUM(ipv4_down),SUM(ipv6_up),SUM(ipv6_down),SUM(accepted),SUM(rejected),SUM("
        "unsupported),MAX(events_lost),MAX(buffers_lost) FROM protocol_samples WHERE minute>=? AND minute<? "
        "AND NOT(session=? AND minute>=?) GROUP BY 1,interface_id,source,basis ORDER BY 1,interface_id");
    sqlite3_bind_int(s.p, 1, bucket);
    sqlite3_bind_int(s.p, 2, local && bucket > 1);
    sqlite3_bind_int64(s.p, 3, from);
    sqlite3_bind_int64(s.p, 4, to);
    bind_text(s.p, 5, exclude);
    sqlite3_bind_int64(s.p, 6, floor);
    Json out = Json::array();
    int result{};
    while ((result = s.step()) == SQLITE_ROW) {
        Json r = {{"minute", sqlite3_column_int64(s.p, 0)}};
        int c = 1;
        for (const auto *k : {"interface_id", "source", "basis", "quality"})
            r[k] = reinterpret_cast<const char *>(sqlite3_column_text(s.p, c++));
        for (const auto *k : {"ipv4_up", "ipv4_down", "ipv6_up", "ipv6_down", "accepted", "rejected",
                              "unsupported", "events_lost", "buffers_lost"})
            r[k] = sqlite3_column_int64(s.p, c++);
        out.push_back(std::move(r));
        if (out.size() > 100000)
            throw std::runtime_error("Protocol result too large; use hour/day aggregation");
    }
    if (result != SQLITE_DONE)
        throw SQLiteError(db_,"step");
    return out;
}
std::string DatabaseManager::ranking_icon_path(const std::string &source,const std::string &identity)const{
 Statement s(db_,"SELECT path FROM traffic_rankings WHERE source=? AND kind='app' AND identity=? ORDER BY minute DESC LIMIT 1");bind_text(s.p,1,source);bind_text(s.p,2,identity);const auto rc=s.step();if(rc==SQLITE_ROW)return reinterpret_cast<const char*>(sqlite3_column_text(s.p,0));if(rc!=SQLITE_DONE)throw SQLiteError(db_,"step");return {};
}
void DatabaseManager::save_rankings(const std::string &session,const Json &rows){
 if(rows.empty())return;if(!batch_)exec("BEGIN IMMEDIATE");
 try{Statement s(db_,"INSERT INTO traffic_rankings VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(session,minute,source,kind,identity,family) DO UPDATE SET upload=excluded.upload,download=excluded.download,quality=excluded.quality,name=excluded.name,path=excluded.path,attribution=excluded.attribution");
  for(const auto &r:rows){bind_text(s.p,1,session);sqlite3_bind_int64(s.p,2,r.at("minute").get<std::int64_t>());int col=3;for(const char *k:{"source","kind","key"})bind_text(s.p,col++,r.at(k));sqlite3_bind_int(s.p,col++,r.at("family"));for(const char *k:{"name","path","attribution"})bind_text(s.p,col++,r.at(k));for(const char *k:{"upload","download","quality"})sqlite3_bind_int64(s.p,col++,r.at(k).get<std::int64_t>());
   if(s.step()!=SQLITE_DONE)throw SQLiteError(db_,"step");sqlite3_reset(s.p);sqlite3_clear_bindings(s.p);}
  if(!batch_)exec("COMMIT");}catch(...){if(!batch_)sqlite3_exec(db_,"ROLLBACK",nullptr,nullptr,nullptr);throw;}
}
Json DatabaseManager::rankings(std::int64_t from,std::int64_t to,const std::string &source,const std::string &kind,const std::string &exclude,std::int64_t floor)const{
 if(from<0||to<=from||to>4223371680LL||(from!=0&&to-from>527040))throw std::invalid_argument("Invalid ranking range");
 Statement s(db_,"SELECT identity,family,MAX(name),MAX(path),MAX(attribution),SUM(upload),SUM(download),MAX(quality&1)+MAX(quality&2)+MAX(quality&4)+MAX(quality&8)+MAX(quality&16)+MAX(quality&32) FROM traffic_rankings WHERE minute>=? AND minute<? AND source=? AND kind=? AND NOT(session=? AND minute>=?) GROUP BY identity,family ORDER BY identity,family");
 sqlite3_bind_int64(s.p,1,from);sqlite3_bind_int64(s.p,2,to);bind_text(s.p,3,source);bind_text(s.p,4,kind);bind_text(s.p,5,exclude);sqlite3_bind_int64(s.p,6,floor);
 Json rows=Json::array();int rc{};while((rc=s.step())==SQLITE_ROW){Json r={{"source",source},{"kind",kind},{"key",reinterpret_cast<const char*>(sqlite3_column_text(s.p,0))},{"family",sqlite3_column_int(s.p,1)}};int c=2;for(const char *k:{"name","path","attribution"})r[k]=reinterpret_cast<const char*>(sqlite3_column_text(s.p,c++));for(const char *k:{"upload","download","quality"})r[k]=sqlite3_column_int64(s.p,c++);rows.push_back(std::move(r));if(rows.size()>65536)throw std::runtime_error("ranking_result_capacity");}
 if(rc!=SQLITE_DONE)throw SQLiteError(db_,"step");return rows;
}
void DatabaseManager::clear_rankings(bool domains){exec(domains?"DELETE FROM traffic_rankings WHERE kind='domain'":"DELETE FROM traffic_rankings");}
void DatabaseManager::prune_rankings(std::int64_t cutoff){Statement s(db_,"DELETE FROM traffic_rankings WHERE minute<?");sqlite3_bind_int64(s.p,1,cutoff);if(s.step()!=SQLITE_DONE)throw SQLiteError(db_,"step");}
void DatabaseManager::export_csv(const std::filesystem::path &path, std::int64_t from,
                                 std::int64_t to) const {
    auto rows = query(from, to, 1);
    std::ofstream out(path, std::ios::binary);
    if (!out)
        throw std::runtime_error("Cannot write export");
    out << "utc_minute,module,metric,value\r\n";
    for (const auto &row : rows)
        out << row["minute"] << ',' << row["module"].get<std::string>() << ','
            << row["metric"].get<std::string>() << ',' << row["value"] << "\r\n";
    out.close();
    if (!out)
        throw std::runtime_error("Export write failed");
}
} // namespace pulsetrace
