/* A stand-in for the Steam library (steam_api64.dll, libsteam_api.so, libsteam_api.dylib) for the tests of `std.steam`: the flat functions the module calls, with
   the layouts of the structures that its documentation gives, written here from the public description (no SDK file is used or copied). It keeps a queue in
   memory: a message sent to a SteamID comes back as received from that SteamID on the same channel, the first RunFrame raises a session request from peer 42 (callback
   1251), and an accepted session raises the callback 9999 (not Steam's) with the accepted SteamID, so the test sees that the module accepted it.
   Set FAKE_STEAM_FAIL=1 to make SteamAPI_InitFlat fail as Steam does without a client. */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#define EXP __declspec(dllexport)
#else
#define EXP __attribute__((visibility("default")))
#endif

#pragma pack(push, 1)
typedef struct {
    int32_t type;
    int32_t cb;
    union {
        uint64_t steamid;
        uint32_t reserved[32];
    } u;
} Ident;
#pragma pack(pop)

typedef struct Msg {
    void *data;
    int32_t cb;
    uint32_t conn;
    Ident peer;
    int64_t conn_user;
    int64_t usec;
    int64_t number;
    void (*free_data)(struct Msg *);
    void (*release)(struct Msg *);
    int32_t channel;
    int32_t flags;
    int64_t user_data;
    uint16_t lane;
    uint16_t pad;
} Msg;

typedef struct {
    int32_t user;
    int32_t id;
    uint8_t *param;
    int32_t cub;
} CbMsg;

#define QMAX 64
static struct { uint64_t from; int channel; int n; uint8_t data[2048]; } queue[QMAX];
static int q_head = 0, q_tail = 0;
static struct { int id; int cub; uint8_t param[200]; } cbs[QMAX];
static int cb_head = 0, cb_tail = 0;
static CbMsg current;
static int raised = 0;
static int user_obj, msgs_obj;

static void push_cb(int id, const void *param, int cub) {
    cbs[cb_tail % QMAX].id = id;
    cbs[cb_tail % QMAX].cub = cub;
    memcpy(cbs[cb_tail % QMAX].param, param, cub);
    cb_tail++;
}

EXP int32_t SteamAPI_InitFlat(char *err) {
    if (getenv("FAKE_STEAM_FAIL")) {
        strcpy(err, "Steam must be running to play this game (fake)");
        return 2;
    }
    return 0;
}
EXP void SteamAPI_Shutdown(void) {}
EXP void SteamAPI_ManualDispatch_Init(void) {}
EXP int32_t SteamAPI_GetHSteamPipe(void) { return 7; }
EXP void SteamAPI_ManualDispatch_RunFrame(int32_t pipe) {
    if (pipe == 7 && !raised) {
        Ident id;
        memset(&id, 0, sizeof id);
        id.type = 16;
        id.cb = 8;
        id.u.steamid = 42;
        push_cb(1251, &id, (int)sizeof id);
        raised = 1;
    }
}
EXP uint8_t SteamAPI_ManualDispatch_GetNextCallback(int32_t pipe, CbMsg *out) {
    if (pipe != 7 || cb_head == cb_tail) return 0;
    out->user = 1;
    out->id = cbs[cb_head % QMAX].id;
    out->param = cbs[cb_head % QMAX].param;
    out->cub = cbs[cb_head % QMAX].cub;
    current = *out;
    return 1;
}
EXP void SteamAPI_ManualDispatch_FreeLastCallback(int32_t pipe) {
    if (pipe == 7 && cb_head != cb_tail) cb_head++;
}
EXP void *SteamAPI_SteamUser_v021(void) { return &user_obj; }
EXP uint64_t SteamAPI_ISteamUser_GetSteamID(void *self) { return self == &user_obj ? 76561198000000001ULL : 0; }
EXP void *SteamAPI_SteamNetworkingMessages_SteamAPI_v002(void) { return &msgs_obj; }
EXP int32_t SteamAPI_ISteamNetworkingMessages_SendMessageToUser(void *self, const Ident *to, const void *data, uint32_t cb, int32_t flags, int32_t channel) {
    if (self != &msgs_obj || to->type != 16 || to->cb != 8 || cb > sizeof queue[0].data || flags != 33 || q_tail - q_head >= QMAX) return 2;
    queue[q_tail % QMAX].from = to->u.steamid;
    queue[q_tail % QMAX].channel = channel;
    queue[q_tail % QMAX].n = (int)cb;
    memcpy(queue[q_tail % QMAX].data, data, cb);
    q_tail++;
    return 1;
}
static void release(Msg *m) {
    free(m->data);
    free(m);
}
EXP int32_t SteamAPI_ISteamNetworkingMessages_ReceiveMessagesOnChannel(void *self, int32_t channel, Msg **out, int32_t max) {
    if (self != &msgs_obj || max < 1) return 0;
    for (int i = q_head; i < q_tail; i++) {
        if (queue[i % QMAX].channel != channel) continue;
        Msg *m = calloc(1, sizeof *m);
        m->cb = queue[i % QMAX].n;
        m->data = malloc(m->cb ? m->cb : 1);
        memcpy(m->data, queue[i % QMAX].data, m->cb);
        m->peer.type = 16;
        m->peer.cb = 8;
        m->peer.u.steamid = queue[i % QMAX].from;
        m->channel = channel;
        m->release = release;
        for (int j = i; j > q_head; j--) queue[j % QMAX] = queue[(j - 1) % QMAX];
        q_head++;
        out[0] = m;
        return 1;
    }
    return 0;
}
EXP uint8_t SteamAPI_ISteamNetworkingMessages_AcceptSessionWithUser(void *self, const Ident *who) {
    if (self != &msgs_obj || who->type != 16 || who->cb != 8) return 0;
    uint64_t id = who->u.steamid;
    push_cb(9999, &id, 8);
    return 1;
}
EXP void SteamAPI_SteamNetworkingMessage_t_Release(Msg *m) { m->release(m); }
