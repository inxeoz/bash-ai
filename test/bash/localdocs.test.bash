#!/usr/bin/env bash
source "$(dirname "${BASH_SOURCE[0]}")/test_helper.bash"
source "${PLUGIN_DIR}/lib-bash/config.bash"
source "${PLUGIN_DIR}/lib-bash/observe.bash"
source "${PLUGIN_DIR}/lib-bash/localdocs.bash"

test_program_strips_wrappers() {
    local out
    out="$(_bash_ai_local_docs_program 'sudo -u root git status')"
    assert_equals "$out" "git"
    out="$(_bash_ai_local_docs_program 'FOO=bar ls -la')"
    assert_equals "$out" "ls"
    out="$(_bash_ai_local_docs_program '/usr/bin/find . -type f')"
    assert_equals "$out" "find"
}

test_localdocs_disabled() {
    setup_test_env
    BASH_AI_LOCAL_DOCS=0
    local out; out="$(_bash_ai_local_docs 'ls -la')"
    assert_equals "$out" ""
    teardown_test_env
}

test_localdocs_help_and_cache() {
    setup_test_env
    local dir; dir="$(mktemp -d)"
    printf '#!/usr/bin/env bash\necho "faketool --help output: use --alpha and --beta"\n' > "$dir/faketool"
    chmod +x "$dir/faketool"
    PATH="$dir:$PATH"
    _BASH_AI_DOCS_KEY=""
    _BASH_AI_DOCS_VALUE=""
    _bash_ai_local_docs_into 'faketool --alpha'
    local out="$_BASH_AI_DOCS_VALUE"
    assert_contains "$out" "Local docs (faketool --help)"
    assert_contains "$out" "--alpha and --beta"
    rm -f "$dir/faketool"
    _bash_ai_local_docs_into 'faketool --alpha'
    local cached="$_BASH_AI_DOCS_VALUE"
    assert_equals "$cached" "$out"
    PATH="${PATH#"$dir:"}"
    rm -rf "$dir"
    teardown_test_env
}

test_localdocs_project_file() {
    setup_test_env
    local dir; dir="$(mktemp -d)"
    printf 'PROJECT_BRIEF_MARKER\n' > "$dir/README.md"
    local old_pwd="$PWD"
    cd "$dir" || return 1
    _BASH_AI_DOCS_KEY=""
    local out; out="$(_bash_ai_local_docs 'ls')"
    cd "$old_pwd" || return 1
    assert_contains "$out" "PROJECT_BRIEF_MARKER"
    rm -rf "$dir"
    teardown_test_env
}

echo "Running local docs tests..."
run_test "Program extraction strips wrappers" test_program_strips_wrappers
run_test "Local docs can be disabled" test_localdocs_disabled
run_test "Help output gathered and cached" test_localdocs_help_and_cache
run_test "Project README added as context" test_localdocs_project_file
finish_tests
