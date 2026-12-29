/* harness-matrix launcher: run one agent's harness-suite matrix inside the
 * guest. The runner prints HARNESS_MATRIX_ROW lines to stdout (captured from
 * the console by the host); this launcher only wires paths/environment and
 * propagates the exit status. */
#include <stdio.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

#ifndef HARNESS_AGENT
#error "HARNESS_AGENT must be defined by the build"
#endif

/* StarryOS's libc exposes getenv but not setenv; pass the environment
 * explicitly through execve instead of mutating ours. */
static char *const child_env[] = {
    "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
    "HOME=/root",
    "HARNESS_CLI_DIR=/opt/harness-cli",
    NULL,
};

int main(void)
{
    pid_t pid = fork();
    if (pid < 0) {
        perror("fork");
        return 1;
    }
    if (pid == 0) {
        char *const argv[] = {
            "/opt/harness/harness-suite",
            "run",
            "--agent",
            HARNESS_AGENT,
            "--registry",
            "/opt/harness/agents.json",
            "--workdir",
            "/tmp/harness-work",
            "--json-out",
            "/tmp/harness-out/host-" HARNESS_AGENT ".json",
            NULL,
        };
        execve(argv[0], argv, child_env);
        perror("exec harness-suite");
        _exit(127);
    }

    int status = 0;
    if (waitpid(pid, &status, 0) < 0) {
        perror("waitpid");
        return 1;
    }
    int code = WIFEXITED(status) ? WEXITSTATUS(status) : 128;
    printf("HARNESS_GUEST_%s_DONE exit=%d\n", HARNESS_AGENT, code);
    fflush(stdout);
    return code;
}
