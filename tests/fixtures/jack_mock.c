// Test-only JACK ABI. One client at a time, no driver, no devices or sockets.
// The process thread is joined before any callback data can be reclaimed.
#define _POSIX_C_SOURCE 200809L
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef struct Port {
    char name[96];
    float samples[128];
    _Atomic unsigned target;
} Port;
typedef struct Client {
    Port ports[16];
    unsigned registered;
    pthread_t thread;
    int running;
    _Atomic unsigned closing, frame;
    int (*process)(unsigned, void *);
    void *user;
    void (*change)(unsigned, unsigned, int, void *);
    void *graph;
} Client;
static Client *active;
static const char *names[] = {
    "GVDJ Test Komplete:playback_FL", "GVDJ Test Komplete:playback_FR",
    "GVDJ Test Logitech PRO X:playback_FL", "GVDJ Test Logitech PRO X:playback_FR"
};
const char *jack_get_version_string(void) { return "test (using PipeWire 1.6.2)"; }
void *jack_client_open(const char *name, unsigned flags, unsigned *status, ...) {
    if (active || flags != 1) return NULL;
    Client *c = calloc(1,sizeof *c);
    if (!c) return NULL;
    for (unsigned i=0;i<4;i++) strcpy(c->ports[i].name,names[i]);
    return active=c;
}
unsigned jack_get_sample_rate(void *c) { return 48000; }
unsigned jack_get_buffer_size(void *c) { return 128; }
const char **jack_get_ports(Client *c, const char *pattern, const char *type, unsigned long flags) {
    if (flags != 5) return NULL;
    const char **list=calloc(5,sizeof *list);
    if (list) for (unsigned i=0; i<4;i++) list[i]=names[3-i];
    return list;
}
void jack_free(void *list) { free(list); }
Port *jack_port_by_id(Client *c,unsigned id) {
    return id>=10 && id<14+c->registered ? &c->ports[id-10] : NULL;
}
Port *jack_port_by_name(Client *c,const char *name) {
    for (unsigned i=0;i<4+c->registered;i++)
        if (!strcmp(c->ports[i].name,name)) return &c->ports[i];
    return NULL;
}
static unsigned id(Port *p) { return 10+(unsigned)(p-active->ports); }
uint64_t jack_port_uuid(Port *p) { return (1ULL<<32) | (id(p)+1); }
Port *jack_port_register(Client *c,const char *name,const char *type,unsigned long flags,unsigned long ns) {
    if(c->registered>=12 || flags!=2) return NULL;
    Port *p=&c->ports[4+c->registered++];
    snprintf(p->name,sizeof p->name,"GenVirtualDJ:%s",name);
    return p;
}
const char *jack_port_name(Port *p){return p->name;}
int jack_connect(Client *c,const char *src,const char *dst){
    Port *p=jack_port_by_name(c,src), *q=jack_port_by_name(c,dst);
    if(!p||!q||id(q)>=14||id(p)<14) return 1;
    atomic_store(&p->target,id(q));
    return 0;
}
int jack_port_disconnect(Client *c,Port *p){
    unsigned target=atomic_exchange(&p->target,0);
    if(target) c->change(id(p),target,0,c->graph);
    return 0;
}
void test_disconnect(unsigned n){
    if(active && n<active->registered) jack_port_disconnect(active,&active->ports[4+n]);
}
int jack_port_connected(Port *p){return atomic_load(&p->target)!=0;}
int jack_port_connected_to(Port *p,const char *name){
    Port *q=jack_port_by_id(active,atomic_load(&p->target));
    return q && !strcmp(q->name,name);
}
float *jack_port_get_buffer(Port *p,unsigned n){return n<=128?p->samples:NULL;}
int jack_set_process_callback(Client *c,int (*f)(unsigned,void*),void *u){
    c->process=f; c->user=u; return 0;
}
int jack_set_port_connect_callback(Client *c,void (*f)(unsigned,unsigned,int,void*),void *u){
    c->change=f; c->graph=u; return 0;
}
int jack_set_sample_rate_callback(Client *c,int (*f)(unsigned,void*),void *u){return 0;}
int jack_set_xrun_callback(Client *c,int (*f)(void*),void *u){return 0;}
void jack_on_shutdown(Client *c,void (*f)(void*),void *u){}
unsigned jack_frame_time(Client *c){return c->frame;}
unsigned jack_last_frame_time(Client *c){return c->frame;}
static void *pump(void *data){
    Client *c=data;
    unsigned notified=0;
    for(unsigned tick=0; !atomic_load(&c->closing); tick++){
        // Deliver graph events after activate/connect, as on a live server.
        for(unsigned i=0;i<c->registered && tick>2;i++){
            Port *p=&c->ports[4+i];
            unsigned dst=atomic_load(&p->target);
            if(dst && !(notified & (1u<<i))){
                notified|=1u<<i;
                c->change(id(p),dst,1,c->graph);
            }
        }
        c->process(128,c->user); c->frame+=128;
        nanosleep(&(struct timespec){0,1000000},NULL);
    }
    return NULL;
}
int jack_activate(Client *c){
    if(pthread_create(&c->thread,NULL,pump,c)) return 1;
    c->running=1; return 0;
}
int jack_deactivate(Client *c){
    if(c->running){
        c->closing=1;
        pthread_join(c->thread,NULL);
        c->running=0;
    }
    return 0;
}
int jack_client_close(Client *c){
    jack_deactivate(c); free(c); active=NULL; return 0;
}
