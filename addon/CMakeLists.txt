cmake_minimum_required(VERSION 3.16)
project(lingxi-addon CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(PkgConfig REQUIRED)
pkg_check_modules(Fcitx5Core REQUIRED IMPORTED_TARGET Fcitx5Core)

add_library(lingxi SHARED
    lingxi-addon.cpp
    ipc_client.cpp
    lxjson.cpp
)
target_link_libraries(lingxi PRIVATE PkgConfig::Fcitx5Core)
# addon 不导出 fcitx5 工厂符号以外的内容
set_target_properties(lingxi PROPERTIES CXX_VISIBILITY_PRESET hidden)
target_compile_options(lingxi PRIVATE -Wall -Wextra)

# ---- 单元测试 ----
enable_testing()

# Release 构建默认带 -DNDEBUG，assert() 会被整体编译掉——测试空转假通过。
# 测试目标强制 -UNDEBUG 恢复断言（M3 修复，顺带修掉由此产生的 unused 警告）。
add_executable(test-lxjson tests/test_lxjson.cpp lxjson.cpp)
target_include_directories(test-lxjson PRIVATE ${CMAKE_SOURCE_DIR})
target_compile_options(test-lxjson PRIVATE -Wall -Wextra -UNDEBUG)
add_test(NAME test-lxjson COMMAND test-lxjson)

add_executable(test-ipc tests/test_ipc.cpp ipc_client.cpp lxjson.cpp)
target_include_directories(test-ipc PRIVATE ${CMAKE_SOURCE_DIR})
target_compile_options(test-ipc PRIVATE -Wall -Wextra -UNDEBUG)
add_test(NAME test-ipc COMMAND test-ipc)

# ---- 用户级安装（~/.local，不污染系统）----
include(GNUInstallDirs)
if (NOT DEFINED FCITX_INSTALL_ADDONDIR)
    set(FCITX_INSTALL_ADDONDIR "${CMAKE_INSTALL_FULL_LIBDIR}/fcitx5")
endif()
if (NOT DEFINED FCITX_INSTALL_PKGDATADIR)
    set(FCITX_INSTALL_PKGDATADIR "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5")
endif()

install(TARGETS lingxi LIBRARY DESTINATION "${FCITX_INSTALL_ADDONDIR}")
# addon 注册名取 conf 文件名（去后缀），必须与 lingxi.conf 的 Addon= 一致：
# 仓库里叫 lingxi-addon.conf.in 模板（inputmethod/lingxi.conf 已占名），安装时生成为 lingxi.conf。
# fcitx5 的 addon 库搜索只覆盖系统目录，用户级安装必须在 Library= 写绝对路径，
# 由 configure_file 在构建时注入真实安装位置，仓库本身不绑定机器路径。
set(LINGXI_LIB "${FCITX_INSTALL_ADDONDIR}/liblingxi")
configure_file(lingxi-addon.conf.in ${CMAKE_BINARY_DIR}/lingxi-addon.conf @ONLY)
install(FILES ${CMAKE_BINARY_DIR}/lingxi-addon.conf
        DESTINATION "${FCITX_INSTALL_PKGDATADIR}/addon" RENAME lingxi.conf)
install(FILES lingxi.conf DESTINATION "${FCITX_INSTALL_PKGDATADIR}/inputmethod")
