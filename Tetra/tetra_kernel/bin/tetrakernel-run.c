/* ============================================================================
 * tetrakernel-run — Safe process wrapper with allowlist/denylist
 *
 * Usage:
 *   tetrakernel-run [--allow-list FILE] [--deny-list FILE] [--] <cmd> [args...]
 *   tetrakernel-run --install   (print suggested profile snippet)
 *   tetrakernel-run --version
 *
 * HARD INVARIANTS:
 *   1. NEVER inject into sudo, su, apt, dpkg, ssh, sshd, systemd, or any
 *      privileged process (hard-coded denylist).
 *   2. Honour TK_DISABLE=1 / TK_ENABLE=0 kill-switch immediately.
 *   3. Skip injection for interactive shells and system commands.
 *   4. Denylist takes precedence over allowlist.
 * ============================================================================
 */

#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <getopt.h>
#include <errno.h>
#include <stdbool.h>

/* default config paths */
#define DEFAULT_ALLOW_FILE "/etc/tetrakernel/allow.conf"
#define DEFAULT_DENY_FILE  "/etc/tetrakernel/deny.conf"
#define DEFAULT_ENV_FILE   "/etc/tetrakernel/tetrakernel.env"
#define EVAL_LIB  "/usr/local/lib/libtetrakernel.so"
#define VERSION   "0.1.0"

/* hard-coded privileged denylist — NEVER injected */
static const char *hard_deny[] = {
    "sudo", "su", "apt", "apt-get", "dpkg", "rpm",
    "ssh", "sshd", "systemd", "systemctl", "init",
    "passwd", "chsh", "chfn", "visudo", "pkexec",
    "login", "polkitd", "dbus-daemon", "gdm", "lightdm",
    "bash", "-bash", "--bash", "sh", "dash", "zsh",
    "screen", "tmux", "setsid", "nohup",
    NULL
};

/* helpers */
static bool match_basename(const char *cmd, const char *pattern);
static bool is_hard_denied(const char *cmd);
static bool is_interactive_candidate(const char *cmd);
static int  load_list(const char *path, char ***lines_out, int *count_out);
static bool is_in_list(const char *cmd, char **list, int count);
static void free_list(char **lines, int count);
static void print_install_hint(void);
static void print_version(void);
static void usage(const char *prog);

int main(int argc, char **argv)
{
    const char *allow_file = DEFAULT_ALLOW_FILE;
    const char *deny_file  = DEFAULT_DENY_FILE;
    char      **allow_list = NULL;
    int         allow_cnt  = 0;
    char      **deny_list  = NULL;
    int         deny_cnt   = 0;
    bool        verbose    = false;
    int         opt;
    int         long_index = 0;

    struct option long_opts[] = {
        { "allow-list", required_argument, NULL, 'a' },
        { "deny-list",  required_argument, NULL, 'd' },
        { "verbose",    no_argument,       NULL, 'v' },
        { "install",    no_argument,       NULL, 'I' },
        { "version",    no_argument,       NULL, 'V' },
        { "help",       no_argument,       NULL, 'h' },
        { NULL, 0, NULL, 0 }
    };

    while ((opt = getopt_long(argc, argv, "a:d:vIVh", long_opts, &long_index)) != -1) {
        switch (opt) {
        case 'a': allow_file = optarg; break;
        case 'd': deny_file  = optarg; break;
        case 'v': verbose    = true;   break;
        case 'I': print_install_hint(); return 0;
        case 'V': print_version();     return 0;
        case 'h': usage(argv[0]);      return 0;
        default:  usage(argv[0]);      return 1;
        }
    }

    if (optind >= argc) {
        fprintf(stderr, "tetrakernel-run: missing command to wrap\n");
        usage(argv[0]);
        return 1;
    }

    const char *target_cmd = argv[optind];

    /* kill-switch: environment pre-check */
    {
        const char *tkd = getenv("TK_DISABLE");
        const char *tke = getenv("TK_ENABLE");
        if ((tkd && tkd[0] == '1' && tkd[1] == '\0') ||
            (tke && tke[0] == '0' && tke[1] == '\0')) {
            if (verbose)
                fprintf(stderr, "tetrakernel-run: kill-switch active, "
                        "exec'ing without injection.\n");
            execvp(target_cmd, &argv[optind]);
            perror("execvp");
            return 127;
        }
    }

    /* hard denylist */
    if (is_hard_denied(target_cmd)) {
        if (verbose)
            fprintf(stderr, "tetrakernel-run: '%s' matches hard denylist, "
                    "skipping injection.\n", target_cmd);
        execvp(target_cmd, &argv[optind]);
        perror("execvp");
        return 127;
    }

    /* skip interactive candidates when stdin is a terminal */
    if (is_interactive_candidate(target_cmd) && isatty(STDIN_FILENO)) {
        if (verbose)
            fprintf(stderr, "tetrakernel-run: '%s' looks interactive, "
                    "skipping injection.\n", target_cmd);
        execvp(target_cmd, &argv[optind]);
        perror("execvp");
        return 127;
    }

    /* load optional allow/deny lists */
    load_list(allow_file, &allow_list, &allow_cnt);
    load_list(deny_file,  &deny_list,  &deny_cnt);

    bool injected = true;

    /* denylist takes precedence */
    if (deny_cnt > 0 && is_in_list(target_cmd, deny_list, deny_cnt)) {
        injected = false;
        if (verbose)
            fprintf(stderr, "tetrakernel-run: '%s' in denylist, "
                    "skipping injection.\n", target_cmd);
    }

    /* allowlist: if present, only allowlisted cmds get injected */
    if (injected && allow_cnt > 0) {
        if (!is_in_list(target_cmd, allow_list, allow_cnt)) {
            injected = false;
            if (verbose)
                fprintf(stderr, "tetrakernel-run: '%s' not in allowlist, "
                        "skipping injection.\n", target_cmd);
        }
    }

    /* exec */
    if (injected) {
        FILE *ef = fopen(DEFAULT_ENV_FILE, "r");
        if (ef) {
            char linebuf[4096];
            while (fgets(linebuf, (int)sizeof(linebuf), ef)) {
                char *p = linebuf;
                while (*p == ' ' || *p == '\t') p++;
                if (*p == '#' || *p == '\n' || *p == '\0') continue;
                size_t ln = strlen(p);
                while (ln > 0 && (p[ln-1] == '\n' || p[ln-1] == '\r'))
                    p[--ln] = '\0';
                if (strchr(p, '='))
                    putenv(strdup(p));
            }
            fclose(ef);
        }
        setenv("LD_PRELOAD", EVAL_LIB, 1);
        setenv("TK_ENABLE", "1", 1);
        if (verbose)
            fprintf(stderr, "tetrakernel-run: injecting %s for '%s'\n",
                    EVAL_LIB, target_cmd);
    } else {
        unsetenv("LD_PRELOAD");
        unsetenv("TK_ENABLE");
    }

    execvp(target_cmd, &argv[optind]);
    perror("execvp");
    free_list(allow_list, allow_cnt);
    free_list(deny_list, deny_cnt);
    return 127;
}

/* ── helpers ─────────────────────────────────────────────────────────── */

static bool match_basename(const char *cmd, const char *pattern)
{
    if (!cmd || !pattern) return false;
    const char *base = strrchr(cmd, '/');
    base = base ? base + 1 : cmd;
    return strcmp(base, pattern) == 0;
}

static bool is_hard_denied(const char *cmd)
{
    for (int i = 0; hard_deny[i] != NULL; i++)
        if (match_basename(cmd, hard_deny[i])) return true;
    return false;
}

static bool is_interactive_candidate(const char *cmd)
{
    static const char *list[] = {
        "bash", "sh", "dash", "zsh", "fish", "ksh",
        "-bash", "--bash", "-sh", "-zsh", NULL
    };
    for (int i = 0; list[i] != NULL; i++)
        if (match_basename(cmd, list[i])) return true;
    return false;
}

static int load_list(const char *path, char ***lines_out, int *count_out)
{
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    int cap = 16;
    int cnt = 0;
    char **list = calloc((size_t)cap, sizeof(char *));
    if (!list) { fclose(f); return -1; }
    char linebuf[1024];
    while (fgets(linebuf, (int)sizeof(linebuf), f)) {
        char *s = linebuf;
        while (*s == ' ' || *s == '\t') s++;
        if (*s == '#' || *s == '\n' || *s == '\0') continue;
        char *e = s + strlen(s) - 1;
        while (e > s && (*e == '\n' || *e == '\r' || *e == ' ')) *e-- = '\0';
        if (*s == '\0') continue;
        if (cnt >= cap) {
            cap *= 2;
            char **tmp = realloc(list, (size_t)cap * sizeof(char *));
            if (!tmp) { free_list(list, cnt); fclose(f); return -1; }
            list = tmp;
        }
        list[cnt] = strdup(s);
        if (!list[cnt]) { free_list(list, cnt); fclose(f); return -1; }
        cnt++;
    }
    fclose(f);
    *lines_out = list;
    *count_out = cnt;
    return 0;
}

static void free_list(char **lines, int count)
{
    for (int i = 0; i < count; i++) free(lines[i]);
    free(lines);
}

static bool is_in_list(const char *cmd, char **list, int count)
{
    for (int i = 0; i < count; i++)
        if (match_basename(cmd, list[i])) return true;
    return false;
}

static void print_install_hint(void)
{
    printf("# TetraKernel suggested config\n");
    printf("mkdir -p /etc/tetrakernel\n");
    printf("# /etc/tetrakernel/allow.conf — one basename per line\n");
    printf("# /etc/tetrakernel/deny.conf  — one basename per line\n");
    printf("# /etc/tetrakernel/tetrakernel.env — KEY=VALUE lines\n");
    printf("ln -sf /usr/local/lib/tetrakernel/tetrakernel-run /usr/local/bin/\n");
}

static void print_version(void)
{
    printf("tetrakernel-run version %s\n", VERSION);
}

static void usage(const char *prog)
{
    fprintf(stderr, "Usage: %s [OPTS] [--] <cmd> [args...]\n", prog);
    fprintf(stderr, "  -a, --allow-list FILE  Allow-list file\n");
    fprintf(stderr, "  -d, --deny-list FILE   Deny-list file\n");
    fprintf(stderr, "  -v, --verbose          Verbose diagnostics\n");
    fprintf(stderr, "  -I, --install          Print install/config hint\n");
    fprintf(stderr, "  -V, --version          Print version\n");
    fprintf(stderr, "  -h, --help             This message\n");
}
