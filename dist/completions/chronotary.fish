# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_chronotary_global_optspecs
    string join \n format= color= now= no-certify strict anchor= fold= timing policy= no-config h/help V/version
end

function __fish_chronotary_needs_command
    # Figure out if the current invocation already has a command.
    set -l cmd (commandline -opc)
    set -e cmd[1]
    argparse -s (__fish_chronotary_global_optspecs) -- $cmd 2>/dev/null
    or return
    if set -q argv[1]
        # Also print the command, so this can be used to figure out what it is.
        echo $argv[1]
        return 1
    end
    return 0
end

function __fish_chronotary_using_subcommand
    set -l cmd (__fish_chronotary_needs_command)
    test -z "$cmd"
    and return 1
    contains -- $cmd[1] $argv
end

complete -c chronotary -n "__fish_chronotary_needs_command" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_needs_command" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_needs_command" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_needs_command" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_needs_command" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_needs_command" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_needs_command" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_needs_command" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_needs_command" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_needs_command" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_needs_command" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_needs_command" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "parse" -d 'Parse an expression and show its canonical form and IR'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "eq" -d 'Decide whether two schedules have the same firing set'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "overlap" -d 'Decide whether two schedules ever fire at the same instant'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "subset" -d 'Decide whether the left schedule fires only when the right one fires'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "never" -d 'Decide whether a schedule ever fires at or after now'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "rare" -d 'Report how often a schedule fires and its longest gap'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "selftest" -d 'Prove the install works: judge cases, oracle differential and witnesses'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "next" -d 'Print the next occurrences after --now'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "prev" -d 'Print the previous occurrences before --now'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "list" -d 'Print all occurrences in a window'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "count" -d 'Count the occurrences in a window'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "version" -d 'Print the version line and the pinned versions'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "completions" -d 'Print a shell completion script'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "man" -d 'Print the roff man page for the tool or one subcommand'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "policies" -d 'Print the DST policy table with citations'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "lint" -d 'Lint one schedule for risky constructs'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "scan" -d 'Scan a repository for cron schedules and report findings'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "demo" -d 'Take a guided tour of the main commands on a fixed clock'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "explain" -d 'Explain a schedule in English with traps and next firings'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "why" -d 'Explain why a schedule did or did not fire at an instant'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "replay" -d 'Show one schedule through a DST transition under several runtimes'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "translate" -d 'Translate a schedule to another dialect, proving it equal or refusing'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "diff" -d 'Show exactly where two schedules differ and write each part back as cron'
complete -c chronotary -n "__fish_chronotary_needs_command" -f -a "pin" -d 'Print one judge fixture row when core and the independent oracle agree'
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand parse" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l dialect -d 'Dialect of both expressions unless overridden' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l runtime -d 'Runtime of both expressions unless overridden' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l tz -d 'Zone of both expressions unless overridden' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l left-dialect -d 'Dialect of the left-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l left-runtime -d 'Runtime of the left-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l left-tz -d 'Zone of the left-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l right-dialect -d 'Dialect of the right-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l right-runtime -d 'Runtime of the right-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l right-tz -d 'Zone of the right-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l since -d 'Domain start for the decision (default: `--now`)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l emit-cert -d 'Write a `chronotary/cert/v1` certificate to this file' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l certify-trace -d 'Print the text-oracle cross-parse trace'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l audit -d 'Re-derive the answer over all 146097 days with the independent oracle'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand eq" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l dialect -d 'Dialect of both expressions unless overridden' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l runtime -d 'Runtime of both expressions unless overridden' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l tz -d 'Zone of both expressions unless overridden' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l left-dialect -d 'Dialect of the left-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l left-runtime -d 'Runtime of the left-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l left-tz -d 'Zone of the left-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l right-dialect -d 'Dialect of the right-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l right-runtime -d 'Runtime of the right-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l right-tz -d 'Zone of the right-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l since -d 'Domain start for the decision (default: `--now`)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l certify-trace -d 'Print the text-oracle cross-parse trace'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l fail-on-overlap -d 'Exit 1 when the schedules overlap'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l audit -d 'Re-derive the answer over all 146097 days with the independent oracle'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand overlap" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l dialect -d 'Dialect of both expressions unless overridden' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l runtime -d 'Runtime of both expressions unless overridden' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l tz -d 'Zone of both expressions unless overridden' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l left-dialect -d 'Dialect of the left-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l left-runtime -d 'Runtime of the left-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l left-tz -d 'Zone of the left-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l right-dialect -d 'Dialect of the right-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l right-runtime -d 'Runtime of the right-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l right-tz -d 'Zone of the right-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l since -d 'Domain start for the decision (default: `--now`)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l emit-cert -d 'Write a `chronotary/cert/v1` certificate to this file' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l certify-trace -d 'Print the text-oracle cross-parse trace'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l audit -d 'Re-derive the answer over all 146097 days with the independent oracle'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand subset" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l runtime -d 'Runtime of the expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l tz -d 'Zone of the expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l emit-cert -d 'Write a `chronotary/cert/v1` certificate to this file' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l certify-trace -d 'Print the text-oracle cross-parse trace'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l audit -d 'Re-derive the answer over all 146097 days with the independent oracle'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand never" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l runtime -d 'Runtime of the expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l tz -d 'Zone of the expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l certify-trace -d 'Print the text-oracle cross-parse trace'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l audit -d 'Re-derive the answer over all 146097 days with the independent oracle'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand rare" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l checks -d 'Number of differential checks' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l seed -d 'Differential seed' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l hostile -d 'Also run the 80 hostile rows of the plan'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand selftest" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l count -d 'Number of occurrences to print' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand next" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l count -d 'Number of occurrences to print' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand prev" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l from -d 'Start of the half-open window' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l to -d 'End of the half-open window' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l count -d 'Maximum number of occurrences to print' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand list" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l from -d 'Start of the half-open window' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l to -d 'End of the half-open window' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand count" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand version" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand completions" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand man" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l runtime -d 'Show only rows for this runtime' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand policies" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l path -d 'File or directory to fix; requires --fix' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l runtime-crontab -d 'Runtime used for crontab files in path mode' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l tz-crontab -d 'Default zone for crontab files without `CRON_TZ` in path mode' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l assume-k8s-zone -d 'Default zone for Kubernetes `CronJobs` without `timeZone` in path mode' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l exclude -d 'Glob patterns to exclude in path mode' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l fail-on -d 'Lowest finding severity that makes the command exit 1' -r -f -a "error\t'Errors only'
warning\t'Warnings and errors'
note\t'Notes, warnings and errors'
never\t'Never fail on findings'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l rules -d 'Only run these rules (comma-separated ids, e.g. CP001,CP003)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l disable -d 'Skip these rules (comma-separated ids, e.g. CP008)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l fix -d 'Print the proven rewrite or refusal; path mode rewrites files in place'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l dry-run -d 'Path mode only: prove everything, print a unified diff, write nothing'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l portable -d 'Require the candidate to be equal under every runtime of the portability set'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand lint" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l output -d 'Write the report atomically to this file instead of stdout' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l fail-on -d 'Lowest finding severity that makes the command exit 1' -r -f -a "error\t'Errors only'
warning\t'Warnings and errors'
note\t'Notes, warnings and errors'
never\t'Never fail on findings'"
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l runtime-crontab -d 'Runtime used for crontab files' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'"
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l tz-crontab -d 'Default zone for crontab files without `CRON_TZ`' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l assume-k8s-zone -d 'Zone assumed for Kubernetes `CronJob` manifests without `spec.timeZone`' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l collision-limit -d 'Maximum schedules per file for collision analysis' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l exclude -d 'Glob pattern to exclude (repeatable)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand scan" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l pause -d 'Wait for Enter between beats'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand demo" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l next -d 'Number of next firings to print (default 5, at most 1000)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand explain" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l runtime -d 'Runtime of the expression (default: the dialect\'s runtime)' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l tz -d 'Zone used when the expression does not carry its own' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l at -d 'The instant to explain; it must carry Z or an offset' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand why" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l runtime -d 'Runtime of the expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l tz -d 'The zone whose transition is replayed' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l runtimes -d 'Comma-separated runtime aliases or policy row ids' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l around -d '`next` or a local date `YYYY-MM-DD`' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand replay" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l from -d 'Source dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l to -d 'Target dialect of the translation' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l from-runtime -d 'Runtime of the source expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l to-runtime -d 'Runtime of the target expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l tz -d 'Zone of the source expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l to-tz -d 'Zone of the target expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand translate" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l dialect -d 'Dialect of both expressions unless overridden' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l runtime -d 'Runtime of both expressions unless overridden' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l tz -d 'Zone of both expressions unless overridden' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l left-dialect -d 'Dialect of the left-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l left-runtime -d 'Runtime of the left-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l left-tz -d 'Zone of the left-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l right-dialect -d 'Dialect of the right-hand expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l right-runtime -d 'Runtime of the right-hand expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l right-tz -d 'Zone of the right-hand expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l to -d 'Target dialect for synthesis (default: the right side\'s dialect)' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand diff" -s V -l version -d 'Print version'
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l at -d 'The instant to pin; it must carry Z or an offset' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l id -d 'The judge case id: EC-JDG- followed by exactly 3 digits' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l dialect -d 'Dialect of the expression' -r -f -a "vixie\t'Vixie/cronie syntax'
posix\t'Strict POSIX syntax'
gha\t'GitHub Actions syntax'
k8s\t'Kubernetes `CronJob` syntax'
robfig\t'Kubernetes dialect with the robfig runtime alias'
quartz\t'Quartz syntax'
aws\t'AWS `EventBridge` syntax'
spring\t'Spring syntax'
systemd\t'systemd syntax'"
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l runtime -d 'Runtime of the expression' -r -f -a "cronie\t'cronie'
debian\t'Debian cron'
vixie4\t'vixie-cron 4.x'
posix\t'POSIX cron'
gha\t'GitHub Actions'
robfig\t'robfig/cron without Kubernetes validation'
k8s\t'Kubernetes `CronJob`'
quartz\t'Quartz'
eventbridge-rule\t'`EventBridge` rule'
eventbridge-scheduler\t'`EventBridge` Scheduler'
spring\t'Spring'
systemd\t'systemd'"
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l tz -d 'Zone of the expression' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l format -d 'Output format' -r -f -a "text\t'Human-readable text'
json\t'One JSON document on stdout'
sarif\t'SARIF 2.1.0 for `lint` and `scan`'
github\t'GitHub workflow-command annotations for `lint` and `scan`'"
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l color -d 'Colour policy for diagnostics' -r -f -a "auto\t'Colour only on a terminal and without `NO_COLOR`'
always\t'Colour unless `NO_COLOR` is set'
never\t'Never colour'"
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l now -d 'The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock)' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l anchor -d 'The anchor for an anchored schedule' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l fold -d 'Which occurrence of an ambiguous local instant to use' -r -f -a "first\t'The first occurrence'
second\t'The second occurrence'"
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l policy -d 'DST policy row id or `gap=...,fold=...` what-if' -r
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l no-certify -d 'Skip independent oracle certification of witnesses'
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l strict -d 'Turn a runtime-dependent answer into E205'
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l timing -d 'Print the elapsed wall-clock time on stderr only'
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -l no-config -d 'Ignore any `.chronotary.toml` file'
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c chronotary -n "__fish_chronotary_using_subcommand pin" -s V -l version -d 'Print version'
