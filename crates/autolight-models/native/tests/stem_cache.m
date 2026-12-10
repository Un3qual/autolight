#include "../stem_coreml.m"
#include <assert.h>
#include <objc/runtime.h>

static NSString *guardedPath;
static IMP originalExists;
static BOOL observedProtectedMiss;
static BOOL check_protected_miss(id files, SEL selector, NSString *path) {
    BOOL exists=((BOOL (*)(id,SEL,NSString *))originalExists)(files,selector,path);
    if (!exists && [path isEqualToString:guardedPath]) {
        // A separate real descriptor must be excluded before the vulnerable
        // cache-miss observation, not merely during the later rename.
        int other=open([path stringByAppendingString:@".lock"].fileSystemRepresentation,O_CREAT|O_RDWR|O_CLOEXEC,0600);
        assert(other>=0);
        int status=flock(other,LOCK_EX|LOCK_NB);
        assert(status<0 && (errno==EWOULDBLOCK || errno==EAGAIN));
        close(other);
        observedProtectedMiss=YES;
    }
    return exists;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        assert(argc == 4);
        char message[1024] = {0};
        NSURL *source = [NSURL fileURLWithPath:@(argv[1])];
        NSURL *cached = [NSURL fileURLWithPath:@(argv[2])];
        if (strcmp(argv[3],"guard") == 0) {
            guardedPath=cached.path;
            Method method=class_getInstanceMethod([NSFileManager class],@selector(fileExistsAtPath:));
            originalExists=method_setImplementation(method,(IMP)check_protected_miss);
        }
        void *pointer = open_cached_model(source, cached, message, NULL, NULL);
        if (!pointer) fprintf(stderr,"%s\n",message);
        assert(pointer);
        if (guardedPath) assert(observedProtectedMiss);
        NSURL *temporary = ((__bridge AutolightStemModel *)pointer).temporary;
        float input = 2.5f, output = 0.0f;
        assert(autolight_stem_predict(pointer,&input,1,NULL,0,&output,1,NULL,0,message));
        assert(output == 2.5f);
        autolight_stem_close(pointer);
        if (strcmp(argv[3],"temporary") == 0) {
            assert(temporary);
            assert(![[NSFileManager defaultManager] fileExistsAtPath:temporary.path]);
        } else {
            assert(!temporary);
            assert([[NSFileManager defaultManager] fileExistsAtPath:cached.path]);
        }
    }
}
