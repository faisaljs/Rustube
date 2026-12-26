// Run Node as an isolated command-line child of yt-dlp, never inside the UI process.
#include <node.h>

int main(int argc, char **argv) {
    return node::Start(argc, argv);
}
