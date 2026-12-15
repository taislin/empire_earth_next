"""Check that Rust host functions handle the live WON lobby operations.

The scripted hosts in replay tests can answer operations the game forgot. Run
python -I tools/won_host_coverage.py -v after changing the lobby hosts. This
source check complements the Linux LAN tests and does not execute the game.
"""
import argparse
import functools
import pathlib
import re
import sys

TOOLS = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
from port.gemini_sweep import blank

CRATES = TOOLS.parent / "crates"

# Each enum is paired with its defining module and the functions that dispatch
# it. Restrict the search to those bodies so replay fixtures and unrelated ops
# with identical names cannot satisfy the check.
CHECKS = {
    "EeWonRouteLogicOp": ("routelogic", """
        modelobj.route_op modelobj.route_list_op modelobj.route_record_op_in routelogic.conn_request
        persistobj.route_op netops.route_op netlogicops.route_op lobbytext.route_op logicshell.route_op
        gamelogic.game_routing_host
    """),
    "EeWonLobbyOp": ("lobbyhost", """
        hostops.lobby_ref modelobj.lobby_op lanown.op persistobj.lobby_op
        netops.lobby_op lobbyops.lobby_op logicshell.lobby_op lobbyops.game_lobby_op
        modelobj.game_lobby_op persistobj.game_lobby_op lobbytext.lobby_op gamelogic.game_lobbycpp_host
    """),
    "EeWonLogicOp": ("logics", """
        netlogicops.logic_op netlogicops.game_model_op lobbytext.logic_op netlogicops.prv_op
        netlogicops.game_only_op logicshell.logic_op gamelogic.game_init_host gamelogic.game_account_host
        gamelogic.game_ping_host
    """),
    "EeWonEeGameOp": ("eegame", """
        modelobj.eegame_op eegame.game_rust_op eegame.real_game_op eegame.op eegame.xfer_name_op
        won_glue.eegame_layer eesplit.game_op lobbytext.eegame_op gamelogic.game_ee_game_host
    """),
    "EeWonEeXferOp": ("eexfer", """
        netops.xfer_op eesplit.xfer_op eexfer.game_xfer_op
    """),
    "EeWonEeGlueOp": ("eeglue", """
        gluesplit.game_op gluesplit.game_one eeglue.op won_glue.field won_glue.set won_glue.host
        won_glue.game_host won_glue.lobby_host
    """),
    "EeWonDlgLogicOp": ("dlglogic", """
        gameprv.dlglogic_op logicshell.dlg_op
    """),
    "EeWonNetDispOp": ("netdisp", """
        netdisp.game_op gameprv.netdisp_op
    """),
    "EeWonEeSoundOp": ("eesound", """
        won_glue.sound_host
    """),
    "EeWonRunOp": ("lobbyrun", """
        lobbyrun.game_run_op lobbyrun.call gameprv.run_op
    """),
    "EeWonLobbyPrvOp": ("lobbyprv", """
        gameprv.game_prv_host
    """),
    "EeWonModelBufOp": ("modelbuf", """
        modelbuf.game_op lobbytext.buf_op
    """),
    "EeWonDirReadOp": ("dirread", """
        dirread.game_op
    """),
    "EeWonLogicMgrOp": ("logicmgr", """
        hostops.logicmgr_ref logicmgr.op
    """),
}

# These variants remain in the wire-up for scripted hosts. The live game
# either performs the work directly or has no listener for a retired control.
# List them individually so a newly added operation still needs a host.
DIRECT_OR_REPLAY = {
    "EeWonRouteLogicOp": """
        RunWithStatus BroadcastLobby YesNo DialogDo DialogReset DialogText
        EvClientChanged EvGroupChanged EvFriendChanged EvAnnounceFriend EvAnnounceClient
        EvGameChanged EvLeftRoom EvSyncGameList
        EvJoinedRoom EvServerChanged EvModeratedGroup EvModeratedServer
        UserIdLookup DirOpRun
        BufNew GameWriteSummary ConnCreateGameObject
    """,  # Model dialogs, async lookups, list notifications and ConnAdvertise via summary_bytes.
    "EeWonLobbyOp": """
        StClientModerated ClientChanged ClientTeamChanged BroadcastLobbyEvent YesNo
        LanClientChanged LanRecvChat LanPasswordDialogRun
        LanSyncGameList LanGameChanged LanJoinedRoom RunOpWithStatusRows RunOpWithStatusMode
        GameWriteSummary WbufSink
    """,  # Model notifications and waits, LanSummaryTake via summary_bytes.
    "EeWonLogicOp": """
        BroadcastLobby BroadcastGameChanged BroadcastDocument BroadcastLoginFields
        OutOfDateDialog ShowCredits ShowTOU AdapterDialog SetAdapter RequestPasswordEmail
        RequestInfoEmail QueryAccount UpdateAccount CreateAccount GetCert RequestSend Elapsed DocBytes
    """,  # Async account flows, typed documents, model prompts and the ping op's own timer and send.
    "EeWonEeGameOp": "ClientName SyncPlayer SyncOption TeamChanged LobbyEvent",  # Staging reads model fields.
    "EeWonEeXferOp": "WaitForWrite Send TimeLeft",  # SocketBody owns the socket and timeout.
}


@functools.cache
def source(module):
    crate = "ee_game" if module == "won_glue" else "ee_won_lobby"
    path = CRATES / crate / "src" / f"{module}.rs"
    return blank(path.read_text(encoding="utf-8"))


def body(text, kind, name):
    match = re.search(rf"\b{kind}\s+{name}\b[^{{]*{{", text)
    if not match:
        raise ValueError(f"missing {kind} {name}")
    depth = 1
    for brace in re.finditer(r"[{}]", text[match.end():]):
        depth += 1 if brace[0] == "{" else -1
        if not depth:
            return text[match.end():match.end() + brace.start()]
    raise ValueError(f"unclosed {kind} {name}")


def enum_values(text, name):
    """The host enums contain unit variants, some reserved for replay tests."""
    values = set()
    for item in body(text, "enum", name).split(","):
        if not item.strip() or "#[cfg(test)]" in item:
            continue
        item = re.sub(r"#\[[^]]*\]", "", item).strip()
        variant = re.fullmatch(r"(\w+)\s*(?:=[^,]*)?", item)
        if not variant:
            raise ValueError(f"unrecognized variant {item!r}")
        values.add(variant[1])
    if not values:
        raise ValueError("no live variants")
    return values


def rust_arms(text, function):
    arms = set()
    for pattern in re.finditer(r"(?:^|[{},;])([^{};,]+)=>", body(text, "fn", function)):
        arm = pattern[1]
        if "#[cfg(test)]" not in arm:
            arms.update(re.findall(r"::(\w+)\b", re.split(r"\bif\b", arm)[0]))
    return arms


def check(name, module, handlers, exceptions, verbose=False):
    values = enum_values(source(module), name)
    answered = set()
    for handler in handlers.split():
        owner, function = handler.split(".")
        answered.update(rust_arms(source(owner), function))
    exceptions = set(exceptions.split())
    missing = values - answered - exceptions
    stale = exceptions - (values - answered)
    if verbose or missing or stale:
        print(f"{name}: {len(values)} live variants, {len(values & answered)} host arms, "
              f"{len(exceptions)} direct or replay, {len(missing)} missing")
    for value in sorted(missing):
        print(f"  {name}::{value} has no host arm")
    for value in sorted(stale):
        print(f"  {name}::{value} no longer needs an exception")
    return len(missing) + len(stale)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("-v", "--verbose", action="store_true")
    args = parser.parse_args()
    errors = 0
    for name, (module, handlers) in CHECKS.items():
        try:
            errors += check(name, module, handlers, DIRECT_OR_REPLAY.get(name, ""), args.verbose)
        except (OSError, ValueError) as error:
            print(f"{name}: {error}")
            errors += 1
    print("won_host_coverage: " + (f"FAIL ({errors})" if errors else "PASS"))
    return int(errors != 0)


if __name__ == "__main__":
    sys.exit(main())
