// Xcode process entry only. Rust owns UIApplicationMain and all delegates.
extern int sugerly_start(int argc, char **argv);
int main(int argc, char **argv) {
    return sugerly_start(argc, argv);
}
