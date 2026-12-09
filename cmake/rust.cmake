# Rust algorithms are linked into the existing desktop host. No runtime DLL,
# network access, rustup install or front-end asset replacement happens here.
find_program(PULSETRACE_CARGO cargo
  HINTS "${CMAKE_SOURCE_DIR}/build/tools/rust/cargo/bin")
if(NOT PULSETRACE_CARGO)
  message(FATAL_ERROR "Rust 1.93.1 required. Run tools/bootstrap-rust.ps1; see docs/build.md")
endif()
set(PULSETRACE_RUST_ENV "RUSTUP_AUTO_INSTALL=0" "RUSTUP_TOOLCHAIN=1.93.1")
if(PULSETRACE_CARGO STREQUAL "${CMAKE_SOURCE_DIR}/build/tools/rust/cargo/bin/cargo.exe")
  list(APPEND PULSETRACE_RUST_ENV
    "CARGO_HOME=${CMAKE_SOURCE_DIR}/build/tools/rust/cargo"
    "RUSTUP_HOME=${CMAKE_SOURCE_DIR}/build/tools/rust/rustup")
endif()
if(MSVC)
  set(PULSETRACE_RUST_TARGET x86_64-pc-windows-msvc)
  set(_rust_name pulsetrace_core.lib)
elseif(MINGW)
  set(PULSETRACE_RUST_TARGET x86_64-pc-windows-gnullvm)
  list(APPEND PULSETRACE_RUST_ENV
    "CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=${CMAKE_C_COMPILER}")
  set(_rust_name libpulsetrace_core.a)
else()
  # Retain the existing non-Windows, desktop-disabled algorithm/test build.
  get_filename_component(_cargo_bin "${PULSETRACE_CARGO}" DIRECTORY)
  find_program(PULSETRACE_RUSTC rustc HINTS "${_cargo_bin}" REQUIRED)
  execute_process(COMMAND ${CMAKE_COMMAND} -E env ${PULSETRACE_RUST_ENV}
    "${PULSETRACE_RUSTC}" -vV OUTPUT_VARIABLE _rust_version
    RESULT_VARIABLE _rust_version_result)
  if(NOT _rust_version_result EQUAL 0 OR NOT _rust_version MATCHES "host: ([^\r\n]+)")
    message(FATAL_ERROR "Cannot determine the installed Rust host target")
  endif()
  set(PULSETRACE_RUST_TARGET "${CMAKE_MATCH_1}")
  set(_rust_name libpulsetrace_core.a)
endif()
set(_rust_profile "$<IF:$<CONFIG:Debug>,debug,release>")
set(_rust_features)
set(_rust_native_sources)
if(WIN32 AND PULSETRACE_BUILD_DESKTOP)
  list(APPEND _rust_features --features sqlite)
  set(_rust_sqlite "${PULSETRACE_DEPS}/sqlite-amalgamation-3540100/sqlite3.c")
  list(APPEND _rust_native_sources "${_rust_sqlite}")
  list(APPEND PULSETRACE_RUST_ENV "PULSETRACE_SQLITE_SOURCE=${_rust_sqlite}")
endif()
set(_rust_profile_arg "$<IF:$<CONFIG:Debug>,dev,release>")
set(_rust_dir "${CMAKE_BINARY_DIR}/cargo")
set(_rust_library "${_rust_dir}/${PULSETRACE_RUST_TARGET}/${_rust_profile}/${_rust_name}")
set(_rust_outputs "${_rust_library}")
set(_rust_collector_commands)
if(WIN32 AND PULSETRACE_BUILD_DESKTOP)
  set(_rust_collector "${_rust_dir}/${PULSETRACE_RUST_TARGET}/${_rust_profile}/PulseTraceCollector.exe")
  set(_rust_maintenance "${_rust_dir}/${PULSETRACE_RUST_TARGET}/${_rust_profile}/PulseTraceMaintenance.exe")
  set(_rust_desktop "${_rust_dir}/${PULSETRACE_RUST_TARGET}/${_rust_profile}/PulseTrace.exe")
  list(APPEND _rust_outputs
    "${_rust_collector}" "${CMAKE_BINARY_DIR}/PulseTraceCollector.exe"
    "${_rust_maintenance}" "${CMAKE_BINARY_DIR}/PulseTraceMaintenance.exe"
    "${_rust_desktop}" "${CMAKE_BINARY_DIR}/PulseTrace.exe")
  list(APPEND _rust_collector_commands
    COMMAND ${CMAKE_COMMAND} -E copy_if_different "${_rust_collector}" "${CMAKE_BINARY_DIR}/PulseTraceCollector.exe"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different "${_rust_maintenance}" "${CMAKE_BINARY_DIR}/PulseTraceMaintenance.exe"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different "${_rust_desktop}" "${CMAKE_BINARY_DIR}/PulseTrace.exe")
endif()
file(GLOB_RECURSE _rust_sources CONFIGURE_DEPENDS "${CMAKE_SOURCE_DIR}/rust/*.rs" "${CMAKE_SOURCE_DIR}/rust/*.sql")
add_custom_command(OUTPUT ${_rust_outputs}
  COMMAND ${CMAKE_COMMAND} -E env ${PULSETRACE_RUST_ENV}
    "${PULSETRACE_CARGO}" build --locked --offline --manifest-path "${CMAKE_SOURCE_DIR}/Cargo.toml"
    --package pulsetrace-core ${_rust_features} --target "${PULSETRACE_RUST_TARGET}"
    --target-dir "${_rust_dir}" --profile "${_rust_profile_arg}"
  ${_rust_collector_commands}
  DEPENDS ${_rust_sources} ${_rust_native_sources} "${CMAKE_SOURCE_DIR}/Cargo.toml"
    "${CMAKE_SOURCE_DIR}/Cargo.lock" "${CMAKE_SOURCE_DIR}/rust/pulsetrace-core/Cargo.toml"
    "${CMAKE_SOURCE_DIR}/rust-toolchain.toml" "${CMAKE_SOURCE_DIR}/.cargo/config.toml"
    "${CMAKE_SOURCE_DIR}/cmake/version.cmake"
  WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
  VERBATIM)
add_custom_target(pulsetrace_rust_build DEPENDS ${_rust_outputs})
add_library(pulsetrace_rust INTERFACE)
add_dependencies(pulsetrace_rust pulsetrace_rust_build)
target_link_libraries(pulsetrace_rust INTERFACE "${_rust_library}")
if(WIN32)
  target_link_libraries(pulsetrace_rust INTERFACE advapi32 bcrypt crypt32 winhttp iphlpapi ole32 oleaut32 runtimeobject kernel32 ntdll userenv ws2_32 dbghelp tdh shell32 user32 wtsapi32 gdiplus xmllite shlwapi wintrust psapi dwmapi rstrtmgr)
else()
  find_package(Threads REQUIRED)
  target_link_libraries(pulsetrace_rust INTERFACE Threads::Threads ${CMAKE_DL_LIBS} m)
  if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    target_link_libraries(pulsetrace_rust INTERFACE rt util)
  endif()
endif()

if(BUILD_TESTING)
  if(WIN32 AND PULSETRACE_BUILD_DESKTOP)
    add_test(NAME rust_collector_standalone_runtime
      COMMAND powershell -NoProfile -ExecutionPolicy Bypass -File
        "${CMAKE_SOURCE_DIR}/tools/test-collector-binary.ps1"
        -Executable "${CMAKE_BINARY_DIR}/PulseTraceCollector.exe")
    set_tests_properties(rust_collector_standalone_runtime PROPERTIES TIMEOUT 15)
  endif()
  add_test(NAME rust_core_unit_tests
    COMMAND ${CMAKE_COMMAND} -E env ${PULSETRACE_RUST_ENV}
      "${PULSETRACE_CARGO}" test --locked --offline --manifest-path "${CMAKE_SOURCE_DIR}/Cargo.toml"
      --package pulsetrace-core ${_rust_features} --target "${PULSETRACE_RUST_TARGET}"
      --target-dir "${_rust_dir}" --profile "${_rust_profile_arg}")
  set_tests_properties(rust_core_unit_tests PROPERTIES
    WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}" TIMEOUT 90)
endif()
