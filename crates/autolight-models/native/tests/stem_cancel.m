#include "../stem_coreml.m"
#include <assert.h>
#include <time.h>

static NSURL *stopWhenCompiled;
static int polls;
static int after_compile(void *context) {
    ++polls;
    return ![[NSFileManager defaultManager] fileExistsAtPath:stopWhenCompiled.path];
}
static int after_three(void *context) { return ++polls < 3; }
int main(int argc, const char **argv) {
    @autoreleasepool {
        assert(argc==3);
        NSURL *source=[NSURL fileURLWithPath:@(argv[1])];
        NSURL *cache=[NSURL fileURLWithPath:@(argv[2])];
        stopWhenCompiled=cache;
        char message[1024]={0};
        void *model=open_cached_model(source,cache,message,after_compile,NULL);
        assert(!model && polls>=4);
        assert(strstr(message,"cancelled"));
        assert([[NSFileManager defaultManager] fileExistsAtPath:cache.path]);
        model=open_cached_model(source,cache,message,NULL,NULL);
        assert(model); autolight_stem_close(model);
        int lock=open([cache.path stringByAppendingString:@".lock"].fileSystemRepresentation,O_RDWR);
        assert(lock>=0 && flock(lock,LOCK_EX|LOCK_NB)==0);
        polls=0;
        struct timespec begin,end;
        clock_gettime(CLOCK_MONOTONIC,&begin);
        model=open_cached_model(source,cache,message,after_three,NULL);
        clock_gettime(CLOCK_MONOTONIC,&end);
        double elapsed=(end.tv_sec-begin.tv_sec)+(end.tv_nsec-begin.tv_nsec)*1e-9;
        assert(!model && polls==3 && elapsed<0.5);
        fprintf(stderr,"compile/load boundary cancels; contended cache lock cancellation %.3f ms\n",elapsed*1000);
        flock(lock,LOCK_UN); close(lock);
    }
}
