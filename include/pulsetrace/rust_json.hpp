#pragma once
#include "pulsetrace/json.hpp"
#include <exception>
#include <stdexcept>
#include <utility>
#include <functional>
namespace pulsetrace::rust {
extern "C" {
void* pt_model_new(std::uint32_t kind) noexcept;
void* pt_model_clone(const void*) noexcept;
void pt_model_delete(void*) noexcept;
void pt_input_pause(void*,bool) noexcept;
std::uint64_t pt_model_counter(const void*) noexcept;
bool pt_process_lifetime_contains(std::uint64_t,std::uint64_t,std::uint64_t,std::uint64_t) noexcept;
std::size_t pt_quote_windows_argument(const std::uint16_t*,std::size_t,std::uint16_t*,std::size_t) noexcept;
int pt_activity_index(const std::uint8_t*,std::size_t,const std::uint8_t*,std::size_t) noexcept;
void pt_model_call(void*,const std::uint8_t*,std::size_t,
                   void (*)(const std::uint8_t*,std::size_t,void*) noexcept,void*) noexcept;
void pt_database_visit(const void*,bool (*)(const std::uint8_t*,std::size_t,void*) noexcept,void*) noexcept;
}
class BackendError:public std::invalid_argument{public:using std::invalid_argument::invalid_argument;};
// Opaque state is allocated, cloned and destroyed by Rust exclusively. JSON
// bytes are borrowed synchronously; callback exceptions are rethrown in C++.
class Model {
 public:
    explicit Model(std::uint32_t kind):handle_(pt_model_new(kind)) {
        if(!handle_) throw std::runtime_error("Rust model unavailable");
    }
    ~Model(){pt_model_delete(handle_);}
    Model(const Model& other):handle_(pt_model_clone(other.handle_)) {
        if(!handle_) throw std::runtime_error("Cannot clone Rust model");
    }
    Model(Model&& other) noexcept:handle_(std::exchange(other.handle_,nullptr)){}
    Model& operator=(Model other) noexcept {std::swap(handle_,other.handle_);return *this;}
    std::uint64_t counter()const noexcept{return pt_model_counter(handle_);}
    void* native_handle()const noexcept{return handle_;}
    Json call(const char* operation,Json params=Json::object()) const {
        const auto request=Json{{"operation",operation},{"params",std::move(params)}}.dump();
        struct Reply {std::string bytes;std::exception_ptr failure;} reply;
        pt_model_call(handle_,reinterpret_cast<const std::uint8_t*>(request.data()),request.size(),
            [](const std::uint8_t* bytes,std::size_t size,void* context) noexcept {
                auto& reply=*static_cast<Reply*>(context);
                try{reply.bytes.assign(reinterpret_cast<const char*>(bytes),size);}
                catch(...){reply.failure=std::current_exception();}
            },&reply);
        if(reply.failure)std::rethrow_exception(reply.failure);
        const auto response=Json::parse(reply.bytes);
        if(!response.at("ok").get<bool>())throw BackendError(response.at("error").get<std::string>());
        return response.at("data");
    }
    void visit(const std::function<void(const std::string&,const Json&)>& visitor)const{
        struct Context{const std::function<void(const std::string&,const Json&)>* visitor;std::exception_ptr failure;} context{&visitor,{}};
        pt_database_visit(handle_,[](const std::uint8_t* bytes,std::size_t size,void* pointer)noexcept->bool{
            auto& context=*static_cast<Context*>(pointer);
            try{const auto response=Json::parse(bytes,bytes+size);if(!response.at("ok").get<bool>())throw BackendError(response.at("error").get<std::string>());
                (*context.visitor)(response.at("session").get<std::string>(),response.at("rows"));return true;
            }catch(...){context.failure=std::current_exception();return false;}
        },&context);
        if(context.failure)std::rethrow_exception(context.failure);
    }
 private:void* handle_{};
};
}
