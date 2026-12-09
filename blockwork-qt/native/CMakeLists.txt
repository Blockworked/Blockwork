cmake_minimum_required(VERSION 3.19)
project(BlockworkWindowLibrary LANGUAGES CXX)
include(FetchContent)

if(POLICY CMP0135)
    cmake_policy(SET CMP0135 NEW)
endif()
if(POLICY CMP0170)
    cmake_policy(SET CMP0170 NEW)
endif()

set(QWINDOWKIT_BUILD_STATIC ON CACHE BOOL "" FORCE)
set(QWINDOWKIT_BUILD_QUICK ON CACHE BOOL "" FORCE)
set(QWINDOWKIT_BUILD_WIDGETS OFF CACHE BOOL "" FORCE)
set(QWINDOWKIT_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(QWINDOWKIT_ENABLE_STYLE_AGENT OFF CACHE BOOL "" FORCE)

# Cache the upstream source in the build directory, outside the checkout.
FetchContent_Declare(QWindowKit
    URL https://codeload.github.com/stdware/qwindowkit/tar.gz/2072958b04820e9e7629f6c40068dee0ce0e9915
    URL_HASH SHA256=82cf5292b7f39729f2d40f63cee340dd77aea3c402d04df735c23b76f98c822c
    TLS_VERIFY ON
)
FetchContent_MakeAvailable(QWindowKit)

# QWindowKit's build-tree forwarding headers include their sources with a
# relative path. MSVC resolves that path from the including source file rather
# than the forwarding header, so QWKQuick cannot find QWKCore's private headers.
# Rewrite the forwarding headers we use to absolute paths; the install tree
# still gets copies of the real headers. Extra arguments are exclude regexes
# matched against the header's path relative to its source dir, mirroring
# QWindowKit's own sync exclusions (QWKCore skips style/ while the style
# agent is off above) so a same-named excluded header can't be rewritten
# over a synced one.
function(_blockwork_absolutize_qwk_forwards _target _src_dir)
  set(_build_dir "${QWindowKit_BINARY_DIR}/out/include/${_target}")
  file(GLOB_RECURSE _headers RELATIVE "${_src_dir}"
    "${_src_dir}/*.h" "${_src_dir}/*.hh" "${_src_dir}/*.hpp" "${_src_dir}/*.hxx")
  foreach(_rel IN LISTS _headers)
    set(_excluded OFF)
    foreach(_pattern IN LISTS ARGN)
      if(_rel MATCHES "${_pattern}")
        set(_excluded ON)
      endif()
    endforeach()
    if(_excluded)
      continue()
    endif()
    get_filename_component(_name "${_rel}" NAME)
    if(_name MATCHES "_p\\.")
      set(_dest "${_build_dir}/private/${_name}")
    else()
      set(_dest "${_build_dir}/${_name}")
    endif()
    if(EXISTS "${_dest}")
      file(TO_CMAKE_PATH "${_src_dir}/${_rel}" _source)
      set(_content "#include \"${_source}\"\n")
      file(READ "${_dest}" _existing)
      if(NOT _existing STREQUAL _content)
        file(WRITE "${_dest}" "${_content}")
      endif()
    endif()
  endforeach()
endfunction()

_blockwork_absolutize_qwk_forwards(QWKCore "${QWindowKit_SOURCE_DIR}/src/core" "^style/")
_blockwork_absolutize_qwk_forwards(QWKQuick "${QWindowKit_SOURCE_DIR}/src/quick")
