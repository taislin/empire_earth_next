//! The lobby's resource table (WONLobbyResource.cpp): every lobby string, image and sound global, the section and
//! key of the lobby's resource files it is read from, in the order the original read them
//! (`LobbyResource_SafeGlueResources`, which looked each section up again as it came) and released them
//! (`LobbyResource_UnloadResources`, the same order: strings emptied, images and sounds released). The globals stay
//! C++ (the lobby's code uses them by name); the C++ pairs each row with its global by name and runs the loads.
//! `golden_resource.txt` holds the original's statements, read from the C++ before the port.

use std::ffi::{c_char, CStr};

/// A resource's kind (the `ResourceConfig::SafeGet*` that reads it).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonResKind {
    String = 0,
    Image = 1,
    Sound = 2,
}

/// One row: the section, the key, the kind, the global's name.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub section: &'static CStr,
    pub key: &'static CStr,
    pub kind: EeWonResKind,
    pub name: &'static CStr,
}

const fn r(section: &'static CStr, key: &'static CStr, kind: EeWonResKind, name: &'static CStr) -> Row {
    Row { section, key, kind, name }
}

/// The table, in the original's load order.
pub static RESOURCES: &[Row] = &[
    r(c"LobbyGlobal", c"Cancel", EeWonResKind::String, c"LobbyGlobal_Cancel_String"),
    r(c"LobbyGlobal", c"Lan", EeWonResKind::String, c"LobbyGlobal_Lan_String"),
    r(c"LobbyGlobal", c"No", EeWonResKind::String, c"LobbyGlobal_No_String"),
    r(c"LobbyGlobal", c"OK", EeWonResKind::String, c"LobbyGlobal_OK_String"),
    r(c"LobbyGlobal", c"Yes", EeWonResKind::String, c"LobbyGlobal_Yes_String"),
    r(c"LobbyGlobal", c"QuickPlay", EeWonResKind::String, c"LobbyGlobal_QuickPlay_String"),
    r(c"LobbyGlobal", c"Searching", EeWonResKind::Image, c"LobbyGlobal_Searching_Image"),
    r(c"LobbyGlobal", c"Firewall", EeWonResKind::Image, c"LobbyGlobal_Firewall_Image"),
    r(c"LobbyGlobal", c"ButtonClick", EeWonResKind::Sound, c"LobbyGlobal_ButtonClick_Sound"),
    r(c"LobbyGlobal", c"LobbyMusic", EeWonResKind::Sound, c"LobbyGlobal_LobbyMusic_Sound"),
    r(c"LobbyGlobal", c"AllReady", EeWonResKind::Sound, c"LobbyGlobal_AllReady_Sound"),
    r(c"LobbyGlobal", c"AllNotReady", EeWonResKind::Sound, c"LobbyGlobal_AllNotReady_Sound"),
    r(c"LobbyGlobal", c"AskToJoinRecv", EeWonResKind::Sound, c"LobbyGlobal_AskToJoinRecv_Sound"),
    r(c"LobbyGlobal", c"Error", EeWonResKind::Sound, c"LobbyGlobal_Error_Sound"),
    r(c"LobbyGlobal", c"FriendJoined", EeWonResKind::Sound, c"LobbyGlobal_FriendJoined_Sound"),
    r(c"LobbyGlobal", c"FriendLeft", EeWonResKind::Sound, c"LobbyGlobal_FriendLeft_Sound"),
    r(c"LobbyGlobal", c"InviteRecv", EeWonResKind::Sound, c"LobbyGlobal_InviteRecv_Sound"),
    r(c"LobbyGlobal", c"PlayerJoined", EeWonResKind::Sound, c"LobbyGlobal_PlayerJoined_Sound"),
    r(c"LobbyGlobal", c"SierraLogon", EeWonResKind::Sound, c"LobbyGlobal_SierraLogon_Sound"),
    r(c"LobbyGlobal", c"WhisperRecv", EeWonResKind::Sound, c"LobbyGlobal_WhisperRecv_Sound"),
    r(c"AccountLogic", c"InvalidCDKeyTitle", EeWonResKind::String, c"AccountLogic_InvalidCDKeyTitle_String"),
    r(c"AccountLogic", c"InvalidCDKeyDetails", EeWonResKind::String, c"AccountLogic_InvalidCDKeyDetails_String"),
    r(c"AddFriendDialog", c"StatusTitle", EeWonResKind::String, c"AddFriendDialog_StatusTitle_String"),
    r(c"AddFriendDialog", c"StatusDetails", EeWonResKind::String, c"AddFriendDialog_StatusDetails_String"),
    r(c"AdminActionDialog", c"Warn", EeWonResKind::String, c"AdminActionDialog_Warn_String"),
    r(c"AdminActionDialog", c"Mute", EeWonResKind::String, c"AdminActionDialog_Mute_String"),
    r(c"AdminActionDialog", c"UnMute", EeWonResKind::String, c"AdminActionDialog_UnMute_String"),
    r(c"AdminActionDialog", c"Kick", EeWonResKind::String, c"AdminActionDialog_Kick_String"),
    r(c"AdminActionDialog", c"Ban", EeWonResKind::String, c"AdminActionDialog_Ban_String"),
    r(c"AdminActionDialog", c"ExplanationOpt", EeWonResKind::String, c"AdminActionDialog_ExplanationOpt_String"),
    r(c"AdminActionDialog", c"ExplanationReq", EeWonResKind::String, c"AdminActionDialog_ExplanationReq_String"),
    r(c"BadUserDialog", c"OneDay", EeWonResKind::String, c"BadUserDialog_OneDay_String"),
    r(c"BadUserDialog", c"OneHour", EeWonResKind::String, c"BadUserDialog_OneHour_String"),
    r(c"BadUserDialog", c"OneMinute", EeWonResKind::String, c"BadUserDialog_OneMinute_String"),
    r(c"BadUserDialog", c"OneSecond", EeWonResKind::String, c"BadUserDialog_OneSecond_String"),
    r(c"BadUserDialog", c"XDays", EeWonResKind::String, c"BadUserDialog_XDays_String"),
    r(c"BadUserDialog", c"XHours", EeWonResKind::String, c"BadUserDialog_XHours_String"),
    r(c"BadUserDialog", c"XMinutes", EeWonResKind::String, c"BadUserDialog_XMinutes_String"),
    r(c"BadUserDialog", c"XSeconds", EeWonResKind::String, c"BadUserDialog_XSeconds_String"),
    r(c"BadUserDialog", c"Infinite", EeWonResKind::String, c"BadUserDialog_Infinite_String"),
    r(c"ChatCommandLogic", c"Whisper", EeWonResKind::String, c"ChatCommandLogic_Whisper_String"),
    r(c"ChatCommandLogic", c"Block", EeWonResKind::String, c"ChatCommandLogic_Block_String"),
    r(c"ChatCommandLogic", c"Emote", EeWonResKind::String, c"ChatCommandLogic_Emote_String"),
    r(c"ChatCommandLogic", c"Ignore", EeWonResKind::String, c"ChatCommandLogic_Ignore_String"),
    r(c"ChatCommandLogic", c"Away", EeWonResKind::String, c"ChatCommandLogic_Away_String"),
    r(c"ChatCommandLogic", c"Invite", EeWonResKind::String, c"ChatCommandLogic_Invite_String"),
    r(c"ChatCommandLogic", c"Uninvite", EeWonResKind::String, c"ChatCommandLogic_Uninvite_String"),
    r(c"ChatCommandLogic", c"Reply", EeWonResKind::String, c"ChatCommandLogic_Reply_String"),
    r(c"ChatCommandLogic", c"Clear", EeWonResKind::String, c"ChatCommandLogic_Clear_String"),
    r(c"ChatCommandLogic", c"Help", EeWonResKind::String, c"ChatCommandLogic_Help_String"),
    r(c"ChatCommandLogic", c"ShowTeam", EeWonResKind::String, c"ChatCommandLogic_ShowTeam_String"),
    r(c"ChatCommandLogic", c"Moderator", EeWonResKind::String, c"ChatCommandLogic_Moderator_String"),
    r(c"ChatCommandLogic", c"ServerMute", EeWonResKind::String, c"ChatCommandLogic_ServerMute_String"),
    r(c"ChatCommandLogic", c"ServerBan", EeWonResKind::String, c"ChatCommandLogic_ServerBan_String"),
    r(c"ChatCommandLogic", c"Mute", EeWonResKind::String, c"ChatCommandLogic_Mute_String"),
    r(c"ChatCommandLogic", c"Ban", EeWonResKind::String, c"ChatCommandLogic_Ban_String"),
    r(c"ChatCommandLogic", c"Unmute", EeWonResKind::String, c"ChatCommandLogic_Unmute_String"),
    r(c"ChatCommandLogic", c"ServerUnmute", EeWonResKind::String, c"ChatCommandLogic_ServerUnmute_String"),
    r(c"ChatCommandLogic", c"Unban", EeWonResKind::String, c"ChatCommandLogic_Unban_String"),
    r(c"ChatCommandLogic", c"ServerUnban", EeWonResKind::String, c"ChatCommandLogic_ServerUnban_String"),
    r(c"ChatCommandLogic", c"Alert", EeWonResKind::String, c"ChatCommandLogic_Alert_String"),
    r(c"ChatCommandLogic", c"Warn", EeWonResKind::String, c"ChatCommandLogic_Warn_String"),
    r(c"ChatCommandLogic", c"HelpHeader", EeWonResKind::String, c"ChatCommandLogic_HelpHeader_String"),
    r(c"ChatCommandLogic", c"HelpHelp", EeWonResKind::String, c"ChatCommandLogic_HelpHelp_String"),
    r(c"ChatCommandLogic", c"ShowTeamHelp", EeWonResKind::String, c"ChatCommandLogic_ShowTeamHelp_String"),
    r(c"ChatCommandLogic", c"WhisperHelp", EeWonResKind::String, c"ChatCommandLogic_WhisperHelp_String"),
    r(c"ChatCommandLogic", c"BlockHelp", EeWonResKind::String, c"ChatCommandLogic_BlockHelp_String"),
    r(c"ChatCommandLogic", c"IgnoreHelp", EeWonResKind::String, c"ChatCommandLogic_IgnoreHelp_String"),
    r(c"ChatCommandLogic", c"ReplyHelp", EeWonResKind::String, c"ChatCommandLogic_ReplyHelp_String"),
    r(c"ChatCommandLogic", c"EmoteHelp", EeWonResKind::String, c"ChatCommandLogic_EmoteHelp_String"),
    r(c"ChatCommandLogic", c"AwayHelp", EeWonResKind::String, c"ChatCommandLogic_AwayHelp_String"),
    r(c"ChatCommandLogic", c"ClearHelp", EeWonResKind::String, c"ChatCommandLogic_ClearHelp_String"),
    r(c"ChatCommandLogic", c"InviteHelp", EeWonResKind::String, c"ChatCommandLogic_InviteHelp_String"),
    r(c"ChatCommandLogic", c"UninviteHelp", EeWonResKind::String, c"ChatCommandLogic_UninviteHelp_String"),
    r(c"ChatCommandLogic", c"MuteHelp", EeWonResKind::String, c"ChatCommandLogic_MuteHelp_String"),
    r(c"ChatCommandLogic", c"UnmuteHelp", EeWonResKind::String, c"ChatCommandLogic_UnmuteHelp_String"),
    r(c"ChatCommandLogic", c"BanHelp", EeWonResKind::String, c"ChatCommandLogic_BanHelp_String"),
    r(c"ChatCommandLogic", c"UnbanHelp", EeWonResKind::String, c"ChatCommandLogic_UnbanHelp_String"),
    r(c"ChatCommandLogic", c"ModeratorHelp", EeWonResKind::String, c"ChatCommandLogic_ModeratorHelp_String"),
    r(c"ChatCommandLogic", c"ServerMuteHelp", EeWonResKind::String, c"ChatCommandLogic_ServerMuteHelp_String"),
    r(c"ChatCommandLogic", c"ServerUnmuteHelp", EeWonResKind::String, c"ChatCommandLogic_ServerUnmuteHelp_String"),
    r(c"ChatCommandLogic", c"ServerBanHelp", EeWonResKind::String, c"ChatCommandLogic_ServerBanHelp_String"),
    r(c"ChatCommandLogic", c"ServerUnbanHelp", EeWonResKind::String, c"ChatCommandLogic_ServerUnbanHelp_String"),
    r(c"ChatCommandLogic", c"AlertHelp", EeWonResKind::String, c"ChatCommandLogic_AlertHelp_String"),
    r(c"ChatCommandLogic", c"WarnHelp", EeWonResKind::String, c"ChatCommandLogic_WarnHelp_String"),
    r(c"ChatCtrl", c"NormalChat", EeWonResKind::String, c"ChatCtrl_NormalChat_String"),
    r(c"ChatCtrl", c"Emote", EeWonResKind::String, c"ChatCtrl_Emote_String"),
    r(c"ChatCtrl", c"TeamChat", EeWonResKind::String, c"ChatCtrl_TeamChat_String"),
    r(c"ChatCtrl", c"TeamEmote", EeWonResKind::String, c"ChatCtrl_TeamEmote_String"),
    r(c"ChatCtrl", c"YouWhisperToYourself", EeWonResKind::String, c"ChatCtrl_YouWhisperToYourself_String"),
    r(c"ChatCtrl", c"YouWhisper", EeWonResKind::String, c"ChatCtrl_YouWhisper_String"),
    r(c"ChatCtrl", c"SomeoneWhispersToYou", EeWonResKind::String, c"ChatCtrl_SomeoneWhispersToYou_String"),
    r(c"ChatCtrl", c"YouWarnSomeone", EeWonResKind::String, c"ChatCtrl_YouWarnSomeone_String"),
    r(c"ChatCtrl", c"YouWarnYourself", EeWonResKind::String, c"ChatCtrl_YouWarnYourself_String"),
    r(c"ChatCtrl", c"SomeoneWarnsYou", EeWonResKind::String, c"ChatCtrl_SomeoneWarnsYou_String"),
    r(c"ChatCtrl", c"SomeoneWarnsSomeone", EeWonResKind::String, c"ChatCtrl_SomeoneWarnsSomeone_String"),
    r(c"ChatCtrl", c"EnteringRoom", EeWonResKind::String, c"ChatCtrl_EnteringRoom_String"),
    r(c"ChatCtrl", c"LeavingRoom", EeWonResKind::String, c"ChatCtrl_LeavingRoom_String"),
    r(c"ChatCtrl", c"Disconnected", EeWonResKind::String, c"ChatCtrl_Disconnected_String"),
    r(c"ChatCtrl", c"YouWereKicked", EeWonResKind::String, c"ChatCtrl_YouWereKicked_String"),
    r(c"ChatCtrl", c"YouWereBannedMinute", EeWonResKind::String, c"ChatCtrl_YouWereBannedMinute_String"),
    r(c"ChatCtrl", c"YouWereBannedMinutes", EeWonResKind::String, c"ChatCtrl_YouWereBannedMinutes_String"),
    r(c"ChatCtrl", c"YouWereBannedHour", EeWonResKind::String, c"ChatCtrl_YouWereBannedHour_String"),
    r(c"ChatCtrl", c"YouWereBannedHours", EeWonResKind::String, c"ChatCtrl_YouWereBannedHours_String"),
    r(c"ChatCtrl", c"YouWereBannedDay", EeWonResKind::String, c"ChatCtrl_YouWereBannedDay_String"),
    r(c"ChatCtrl", c"YouWereBannedDays", EeWonResKind::String, c"ChatCtrl_YouWereBannedDays_String"),
    r(c"ChatCtrl", c"YouWereBannedIndefinitely", EeWonResKind::String, c"ChatCtrl_YouWereBannedIndefinitely_String"),
    r(c"ChatCtrl", c"SomeoneWasKicked", EeWonResKind::String, c"ChatCtrl_SomeoneWasKicked_String"),
    r(c"ChatCtrl", c"SomeoneWasBannedMinute", EeWonResKind::String, c"ChatCtrl_SomeoneWasBannedMinute_String"),
    r(c"ChatCtrl", c"SomeoneWasBannedMinutes", EeWonResKind::String, c"ChatCtrl_SomeoneWasBannedMinutes_String"),
    r(c"ChatCtrl", c"SomeoneWasBannedHour", EeWonResKind::String, c"ChatCtrl_SomeoneWasBannedHour_String"),
    r(c"ChatCtrl", c"SomeoneWasBannedHours", EeWonResKind::String, c"ChatCtrl_SomeoneWasBannedHours_String"),
    r(c"ChatCtrl", c"SomeoneWasBannedDay", EeWonResKind::String, c"ChatCtrl_SomeoneWasBannedDay_String"),
    r(c"ChatCtrl", c"SomeoneWasBannedDays", EeWonResKind::String, c"ChatCtrl_SomeoneWasBannedDays_String"),
    r(
        c"ChatCtrl",
        c"SomeoneWasBannedIndefinitely",
        EeWonResKind::String,
        c"ChatCtrl_SomeoneWasBannedIndefinitely_String",
    ),
    r(c"ChatCtrl", c"YouWereUnmuted", EeWonResKind::String, c"ChatCtrl_YouWereUnmuted_String"),
    r(c"ChatCtrl", c"YouWereMutedMinute", EeWonResKind::String, c"ChatCtrl_YouWereMutedMinute_String"),
    r(c"ChatCtrl", c"YouWereMutedMinutes", EeWonResKind::String, c"ChatCtrl_YouWereMutedMinutes_String"),
    r(c"ChatCtrl", c"YouWereMutedHour", EeWonResKind::String, c"ChatCtrl_YouWereMutedHour_String"),
    r(c"ChatCtrl", c"YouWereMutedHours", EeWonResKind::String, c"ChatCtrl_YouWereMutedHours_String"),
    r(c"ChatCtrl", c"YouWereMutedDay", EeWonResKind::String, c"ChatCtrl_YouWereMutedDay_String"),
    r(c"ChatCtrl", c"YouWereMutedDays", EeWonResKind::String, c"ChatCtrl_YouWereMutedDays_String"),
    r(c"ChatCtrl", c"YouWereMutedIndefinitely", EeWonResKind::String, c"ChatCtrl_YouWereMutedIndefinitely_String"),
    r(c"ChatCtrl", c"SomeoneWasUnmuted", EeWonResKind::String, c"ChatCtrl_SomeoneWasUnmuted_String"),
    r(c"ChatCtrl", c"SomeoneWasMutedMinute", EeWonResKind::String, c"ChatCtrl_SomeoneWasMutedMinute_String"),
    r(c"ChatCtrl", c"SomeoneWasMutedMinutes", EeWonResKind::String, c"ChatCtrl_SomeoneWasMutedMinutes_String"),
    r(c"ChatCtrl", c"SomeoneWasMutedHour", EeWonResKind::String, c"ChatCtrl_SomeoneWasMutedHour_String"),
    r(c"ChatCtrl", c"SomeoneWasMutedHours", EeWonResKind::String, c"ChatCtrl_SomeoneWasMutedHours_String"),
    r(c"ChatCtrl", c"SomeoneWasMutedDay", EeWonResKind::String, c"ChatCtrl_SomeoneWasMutedDay_String"),
    r(c"ChatCtrl", c"SomeoneWasMutedDays", EeWonResKind::String, c"ChatCtrl_SomeoneWasMutedDays_String"),
    r(
        c"ChatCtrl",
        c"SomeoneWasMutedIndefinitely",
        EeWonResKind::String,
        c"ChatCtrl_SomeoneWasMutedIndefinitely_String",
    ),
    r(c"ChatCtrl", c"ModeratorComment", EeWonResKind::String, c"ChatCtrl_ModeratorComment_String"),
    r(c"ChatCtrl", c"AlertComment", EeWonResKind::String, c"ChatCtrl_AlertComment_String"),
    r(c"ChatCtrl", c"ServerAlert", EeWonResKind::String, c"ChatCtrl_ServerAlert_String"),
    r(
        c"ChatCtrl",
        c"ServerShutdownStartedMinute",
        EeWonResKind::String,
        c"ChatCtrl_ServerShutdownStartedMinute_String",
    ),
    r(
        c"ChatCtrl",
        c"ServerShutdownStartedMinutes",
        EeWonResKind::String,
        c"ChatCtrl_ServerShutdownStartedMinutes_String",
    ),
    r(c"ChatCtrl", c"ServerShutdownStartedHour", EeWonResKind::String, c"ChatCtrl_ServerShutdownStartedHour_String"),
    r(c"ChatCtrl", c"ServerShutdownStartedHours", EeWonResKind::String, c"ChatCtrl_ServerShutdownStartedHours_String"),
    r(c"ChatCtrl", c"ServerShutdownStartedDay", EeWonResKind::String, c"ChatCtrl_ServerShutdownStartedDay_String"),
    r(c"ChatCtrl", c"ServerShutdownStartedDays", EeWonResKind::String, c"ChatCtrl_ServerShutdownStartedDays_String"),
    r(c"ChatCtrl", c"ServerShutdownAborted", EeWonResKind::String, c"ChatCtrl_ServerShutdownAborted_String"),
    r(c"ChatCtrl", c"SomeoneInvitesYou", EeWonResKind::String, c"ChatCtrl_SomeoneInvitesYou_String"),
    r(c"ChatCtrl", c"SomeoneUninvitesYou", EeWonResKind::String, c"ChatCtrl_SomeoneUninvitesYou_String"),
    r(c"ChatCtrl", c"YouInviteSomeone", EeWonResKind::String, c"ChatCtrl_YouInviteSomeone_String"),
    r(c"ChatCtrl", c"YouUninviteSomeone", EeWonResKind::String, c"ChatCtrl_YouUninviteSomeone_String"),
    r(c"ChatCtrl", c"SomeoneInvitesYouExpl", EeWonResKind::String, c"ChatCtrl_SomeoneInvitesYouExpl_String"),
    r(c"ChatCtrl", c"SomeoneUninvitesYouExpl", EeWonResKind::String, c"ChatCtrl_SomeoneUninvitesYouExpl_String"),
    r(c"ChatCtrl", c"YouInviteSomeoneExpl", EeWonResKind::String, c"ChatCtrl_YouInviteSomeoneExpl_String"),
    r(c"ChatCtrl", c"YouUninviteSomeoneExpl", EeWonResKind::String, c"ChatCtrl_YouUninviteSomeoneExpl_String"),
    r(c"ChatCtrl", c"Accept", EeWonResKind::String, c"ChatCtrl_Accept_String"),
    r(c"ChatCtrl", c"Reject", EeWonResKind::String, c"ChatCtrl_Reject_String"),
    r(c"ChatCtrl", c"SomeoneAsksToJoin", EeWonResKind::String, c"ChatCtrl_SomeoneAsksToJoin_String"),
    r(c"ChatCtrl", c"SomeoneAsksToJoinExpl", EeWonResKind::String, c"ChatCtrl_SomeoneAsksToJoinExpl_String"),
    r(c"ChatCtrl", c"ClientNotOnServer", EeWonResKind::String, c"ChatCtrl_ClientNotOnServer_String"),
    r(c"ChatCtrl", c"ClientInGame", EeWonResKind::String, c"ChatCtrl_ClientInGame_String"),
    r(c"ChatCtrl", c"ClientInChat", EeWonResKind::String, c"ChatCtrl_ClientInChat_String"),
    r(c"ChatCtrl", c"ClientInGameAndChat", EeWonResKind::String, c"ChatCtrl_ClientInGameAndChat_String"),
    r(c"ChatCtrl", c"ClientIsAnonymous", EeWonResKind::String, c"ChatCtrl_ClientIsAnonymous_String"),
    r(c"ChatCtrl", c"FriendIsChatting", EeWonResKind::String, c"ChatCtrl_FriendIsChatting_String"),
    r(c"ChatCtrl", c"FriendIsInGameStaging", EeWonResKind::String, c"ChatCtrl_FriendIsInGameStaging_String"),
    r(c"ChatCtrl", c"FriendIsPlaying", EeWonResKind::String, c"ChatCtrl_FriendIsPlaying_String"),
    r(c"ChatCtrl", c"FriendIsOn", EeWonResKind::String, c"ChatCtrl_FriendIsOn_String"),
    r(c"ChatCtrl", c"FriendIsNotOnline", EeWonResKind::String, c"ChatCtrl_FriendIsNotOnline_String"),
    r(c"ChatCtrl", c"PlayerKicked", EeWonResKind::String, c"ChatCtrl_PlayerKicked_String"),
    r(c"ChatCtrl", c"PlayerBanned", EeWonResKind::String, c"ChatCtrl_PlayerBanned_String"),
    r(c"ChatCtrl", c"FriendJoined", EeWonResKind::String, c"ChatCtrl_FriendJoined_String"),
    r(c"ChatCtrl", c"FriendLeft", EeWonResKind::String, c"ChatCtrl_FriendLeft_String"),
    r(c"ChatCtrl", c"TeamMemberJoined", EeWonResKind::String, c"ChatCtrl_TeamMemberJoined_String"),
    r(c"ChatCtrl", c"TeamMemberLeft", EeWonResKind::String, c"ChatCtrl_TeamMemberLeft_String"),
    r(c"ChatCtrl", c"TeamMembers", EeWonResKind::String, c"ChatCtrl_TeamMembers_String"),
    r(c"ChatCtrl", c"IgnoreList", EeWonResKind::String, c"ChatCtrl_IgnoreList_String"),
    r(c"ChooseNetworkAdapterDialog", c"Default", EeWonResKind::String, c"ChooseNetworkAdapterDialog_Default_String"),
    r(c"ChooseNetworkAdapterDialog", c"Unknown", EeWonResKind::String, c"ChooseNetworkAdapterDialog_Unknown_String"),
    r(c"ClientOptionsCtrl", c"Whisper", EeWonResKind::String, c"ClientOptionsCtrl_Whisper_String"),
    r(c"ClientOptionsCtrl", c"Invite", EeWonResKind::String, c"ClientOptionsCtrl_Invite_String"),
    r(c"ClientOptionsCtrl", c"Uninvite", EeWonResKind::String, c"ClientOptionsCtrl_Uninvite_String"),
    r(c"ClientOptionsCtrl", c"AddToFriends", EeWonResKind::String, c"ClientOptionsCtrl_AddToFriends_String"),
    r(c"ClientOptionsCtrl", c"RemoveFromFriends", EeWonResKind::String, c"ClientOptionsCtrl_RemoveFromFriends_String"),
    r(c"ClientOptionsCtrl", c"ClearAFK", EeWonResKind::String, c"ClientOptionsCtrl_ClearAFK_String"),
    r(c"ClientOptionsCtrl", c"SetAFK", EeWonResKind::String, c"ClientOptionsCtrl_SetAFK_String"),
    r(c"ClientOptionsCtrl", c"Ignore", EeWonResKind::String, c"ClientOptionsCtrl_Ignore_String"),
    r(c"ClientOptionsCtrl", c"Unignore", EeWonResKind::String, c"ClientOptionsCtrl_Unignore_String"),
    r(c"ClientOptionsCtrl", c"Block", EeWonResKind::String, c"ClientOptionsCtrl_Block_String"),
    r(c"ClientOptionsCtrl", c"Unblock", EeWonResKind::String, c"ClientOptionsCtrl_Unblock_String"),
    r(c"ClientOptionsCtrl", c"Warn", EeWonResKind::String, c"ClientOptionsCtrl_Warn_String"),
    r(c"ClientOptionsCtrl", c"Mute", EeWonResKind::String, c"ClientOptionsCtrl_Mute_String"),
    r(c"ClientOptionsCtrl", c"UnMute", EeWonResKind::String, c"ClientOptionsCtrl_UnMute_String"),
    r(c"ClientOptionsCtrl", c"Kick", EeWonResKind::String, c"ClientOptionsCtrl_Kick_String"),
    r(c"ClientOptionsCtrl", c"Ban", EeWonResKind::String, c"ClientOptionsCtrl_Ban_String"),
    r(c"DirectConnectionOptionsCtrl", c"Connect", EeWonResKind::String, c"DirectConnectionOptionsCtrl_Connect_String"),
    r(c"DirectConnectionOptionsCtrl", c"Refresh", EeWonResKind::String, c"DirectConnectionOptionsCtrl_Refresh_String"),
    r(c"DirectConnectionOptionsCtrl", c"Remove", EeWonResKind::String, c"DirectConnectionOptionsCtrl_Remove_String"),
    r(c"FriendOptionsCtrl", c"Locate", EeWonResKind::String, c"FriendOptionsCtrl_Locate_String"),
    r(c"FriendOptionsCtrl", c"RefreshList", EeWonResKind::String, c"FriendOptionsCtrl_RefreshList_String"),
    r(c"FriendOptionsCtrl", c"RemoveFromFriends", EeWonResKind::String, c"FriendOptionsCtrl_RemoveFromFriends_String"),
    r(c"FriendsListCtrl", c"Unknown", EeWonResKind::Image, c"FriendsListCtrl_Unknown_Image"),
    r(c"FriendsListCtrl", c"NotFound", EeWonResKind::Image, c"FriendsListCtrl_NotFound_Image"),
    r(c"FriendsListCtrl", c"InChat", EeWonResKind::Image, c"FriendsListCtrl_InChat_Image"),
    r(c"FriendsListCtrl", c"InGame", EeWonResKind::Image, c"FriendsListCtrl_InGame_Image"),
    r(c"GameOptionsPopup", c"Join", EeWonResKind::String, c"GameOptionsPopup_Join_String"),
    r(c"GameOptionsPopup", c"Ping", EeWonResKind::String, c"GameOptionsPopup_Ping_String"),
    r(c"GameOptionsPopup", c"QueryDetails", EeWonResKind::String, c"GameOptionsPopup_QueryDetails_String"),
    r(c"GameOptionsPopup", c"HideDetails", EeWonResKind::String, c"GameOptionsPopup_HideDetails_String"),
    r(c"GameOptionsPopup", c"ShowDetails", EeWonResKind::String, c"GameOptionsPopup_ShowDetails_String"),
    r(c"GameOptionsPopup", c"Remove", EeWonResKind::String, c"GameOptionsPopup_Remove_String"),
    r(c"GameStagingCtrl", c"Ready", EeWonResKind::String, c"GameStagingCtrl_Ready_String"),
    r(c"GameStagingCtrl", c"NotReady", EeWonResKind::String, c"GameStagingCtrl_NotReady_String"),
    r(c"GameStagingCtrl", c"StartGame", EeWonResKind::String, c"GameStagingCtrl_StartGame_String"),
    r(c"GameStagingCtrl", c"LeaveGame", EeWonResKind::String, c"GameStagingCtrl_LeaveGame_String"),
    r(c"GameStagingCtrl", c"DissolveGame", EeWonResKind::String, c"GameStagingCtrl_DissolveGame_String"),
    r(c"GameStagingLogic", c"KickedTitle", EeWonResKind::String, c"GameStagingLogic_KickedTitle_String"),
    r(c"GameStagingLogic", c"KickedDetails", EeWonResKind::String, c"GameStagingLogic_KickedDetails_String"),
    r(c"GameStagingLogic", c"BannedTitle", EeWonResKind::String, c"GameStagingLogic_BannedTitle_String"),
    r(c"GameStagingLogic", c"BannedDetails", EeWonResKind::String, c"GameStagingLogic_BannedDetails_String"),
    r(
        c"GameStagingLogic",
        c"ConnectWarningTitle1",
        EeWonResKind::String,
        c"GameStagingLogic_ConnectWarningTitle1_String",
    ),
    r(
        c"GameStagingLogic",
        c"ConnectWarningDetails1",
        EeWonResKind::String,
        c"GameStagingLogic_ConnectWarningDetails1_String",
    ),
    r(
        c"GameStagingLogic",
        c"ConnectWarningTitle2",
        EeWonResKind::String,
        c"GameStagingLogic_ConnectWarningTitle2_String",
    ),
    r(
        c"GameStagingLogic",
        c"ConnectWarningDetails2",
        EeWonResKind::String,
        c"GameStagingLogic_ConnectWarningDetails2_String",
    ),
    r(
        c"GameStagingLogic",
        c"ConnectWarningTitle3",
        EeWonResKind::String,
        c"GameStagingLogic_ConnectWarningTitle3_String",
    ),
    r(
        c"GameStagingLogic",
        c"ConnectWarningDetails3",
        EeWonResKind::String,
        c"GameStagingLogic_ConnectWarningDetails3_String",
    ),
    r(c"GameStagingLogic", c"NoPingReplyError", EeWonResKind::String, c"GameStagingLogic_NoPingReplyError_String"),
    r(
        c"GameStagingLogic",
        c"GettingGameInfoTitle",
        EeWonResKind::String,
        c"GameStagingLogic_GettingGameInfoTitle_String",
    ),
    r(
        c"GameStagingLogic",
        c"GettingGameInfoDetails",
        EeWonResKind::String,
        c"GameStagingLogic_GettingGameInfoDetails_String",
    ),
    r(c"GameStagingLogic", c"JoinGameErrorTitle", EeWonResKind::String, c"GameStagingLogic_JoinGameErrorTitle_String"),
    r(c"GameStagingLogic", c"VerifyingPingTitle", EeWonResKind::String, c"GameStagingLogic_VerifyingPingTitle_String"),
    r(
        c"GameStagingLogic",
        c"VerifyingPingDetails",
        EeWonResKind::String,
        c"GameStagingLogic_VerifyingPingDetails_String",
    ),
    r(c"GameStagingLogic", c"DissolveGame", EeWonResKind::String, c"GameStagingLogic_DissolveGame_String"),
    r(
        c"GameStagingLogic",
        c"DissolveGameConfirm",
        EeWonResKind::String,
        c"GameStagingLogic_DissolveGameConfirm_String",
    ),
    r(c"GameStagingLogic", c"LeaveGame", EeWonResKind::String, c"GameStagingLogic_LeaveGame_String"),
    r(c"GameStagingLogic", c"LeaveGameConfirm", EeWonResKind::String, c"GameStagingLogic_LeaveGameConfirm_String"),
    r(
        c"GameStagingLogic",
        c"NoQuickPlayGameTitle",
        EeWonResKind::String,
        c"GameStagingLogic_NoQuickPlayGameTitle_String",
    ),
    r(
        c"GameStagingLogic",
        c"NoQuickPlayGameDetails",
        EeWonResKind::String,
        c"GameStagingLogic_NoQuickPlayGameDetails_String",
    ),
    r(c"GameUserListCtrl", c"Ban", EeWonResKind::String, c"GameUserListCtrl_Ban_String"),
    r(c"GameUserListCtrl", c"Kick", EeWonResKind::String, c"GameUserListCtrl_Kick_String"),
    r(c"GameUserListCtrl", c"Ready", EeWonResKind::Image, c"GameUserListCtrl_Ready_Image"),
    r(c"InternetQuickPlay", c"Welcome", EeWonResKind::String, c"InternetQuickPlay_Welcome_String"),
    r(c"InternetQuickPlay", c"UserWelcome", EeWonResKind::String, c"InternetQuickPlay_UserWelcome_String"),
    r(c"JoinResponse", c"Joined", EeWonResKind::String, c"JoinResponse_Joined_String"),
    r(c"JoinResponse", c"ServerFull", EeWonResKind::String, c"JoinResponse_ServerFull_String"),
    r(c"JoinResponse", c"InviteOnly", EeWonResKind::String, c"JoinResponse_InviteOnly_String"),
    r(c"JoinResponse", c"AskToJoin", EeWonResKind::String, c"JoinResponse_AskToJoin_String"),
    r(c"JoinResponse", c"GameInProgress", EeWonResKind::String, c"JoinResponse_GameInProgress_String"),
    r(c"JoinResponse", c"InvalidPassword", EeWonResKind::String, c"JoinResponse_InvalidPassword_String"),
    r(c"JoinResponse", c"NotOnLAN", EeWonResKind::String, c"JoinResponse_NotOnLAN_String"),
    r(c"JoinResponse", c"Blocked", EeWonResKind::String, c"JoinResponse_Blocked_String"),
    r(c"JoinResponse", c"Unknown", EeWonResKind::String, c"JoinResponse_Unknown_String"),
    r(c"LANLogic", c"SocketBindError", EeWonResKind::String, c"LANLogic_SocketBindError_String"),
    r(c"LANLogic", c"SocketListenError", EeWonResKind::String, c"LANLogic_SocketListenError_String"),
    r(c"LANLogic", c"ConnectToGameTitle", EeWonResKind::String, c"LANLogic_ConnectToGameTitle_String"),
    r(c"LANLogic", c"ConnectToGameDetails", EeWonResKind::String, c"LANLogic_ConnectToGameDetails_String"),
    r(c"LANLogic", c"CheckingAddressTitle", EeWonResKind::String, c"LANLogic_CheckingAddressTitle_String"),
    r(c"LANLogic", c"CheckingAddressDetails", EeWonResKind::String, c"LANLogic_CheckingAddressDetails_String"),
    r(c"LANLogic", c"RegisterTitle", EeWonResKind::String, c"LANLogic_RegisterTitle_String"),
    r(c"LANLogic", c"RegisterDetails", EeWonResKind::String, c"LANLogic_RegisterDetails_String"),
    r(c"LANLogic", c"JoinFailure", EeWonResKind::String, c"LANLogic_JoinFailure_String"),
    r(c"LANLogic", c"JoinReplyError", EeWonResKind::String, c"LANLogic_JoinReplyError_String"),
    r(c"LANLogic", c"InvalidSubnet", EeWonResKind::String, c"LANLogic_InvalidSubnet_String"),
    r(c"LobbyContainer", c"InitStart", EeWonResKind::String, c"LobbyContainer_InitStart_String"),
    r(c"LobbyContainer", c"InitFailed", EeWonResKind::String, c"LobbyContainer_InitFailed_String"),
    r(c"LobbyContainer", c"CheckingVersion", EeWonResKind::String, c"LobbyContainer_CheckingVersion_String"),
    r(c"LobbyContainer", c"QueryingServers", EeWonResKind::String, c"LobbyContainer_QueryingServers_String"),
    r(c"LobbyContainer", c"NoConnection", EeWonResKind::String, c"LobbyContainer_NoConnection_String"),
    r(c"LobbyContainer", c"DNSLookupFailed", EeWonResKind::String, c"LobbyContainer_DNSLookupFailed_String"),
    r(c"LobbyContainer", c"DirLookupFailure", EeWonResKind::String, c"LobbyContainer_DirLookupFailure_String"),
    r(c"LobbyContainer", c"VersionCheckFailure", EeWonResKind::String, c"LobbyContainer_VersionCheckFailure_String"),
    r(c"LobbyContainer", c"InitComplete", EeWonResKind::String, c"LobbyContainer_InitComplete_String"),
    r(c"LobbyContainer", c"NoServers", EeWonResKind::String, c"LobbyContainer_NoServers_String"),
    r(c"LobbyContainer", c"AuthServers", EeWonResKind::String, c"LobbyContainer_AuthServers_String"),
    r(c"LobbyContainer", c"AccountServers", EeWonResKind::String, c"LobbyContainer_AccountServers_String"),
    r(c"LobbyContainer", c"VersionServers", EeWonResKind::String, c"LobbyContainer_VersionServers_String"),
    r(c"LobbyContainer", c"CreateAccountTitle", EeWonResKind::String, c"LobbyContainer_CreateAccountTitle_String"),
    r(c"LobbyContainer", c"CreateAccountDetails", EeWonResKind::String, c"LobbyContainer_CreateAccountDetails_String"),
    r(
        c"LobbyContainer",
        c"RetrievePasswordTitle",
        EeWonResKind::String,
        c"LobbyContainer_RetrievePasswordTitle_String",
    ),
    r(
        c"LobbyContainer",
        c"RetrievePasswordDetails",
        EeWonResKind::String,
        c"LobbyContainer_RetrievePasswordDetails_String",
    ),
    r(
        c"LobbyContainer",
        c"RetrieveUsernameTitle",
        EeWonResKind::String,
        c"LobbyContainer_RetrieveUsernameTitle_String",
    ),
    r(
        c"LobbyContainer",
        c"RetrieveUsernameDetails",
        EeWonResKind::String,
        c"LobbyContainer_RetrieveUsernameDetails_String",
    ),
    r(c"LobbyContainer", c"QueryAccountTitle", EeWonResKind::String, c"LobbyContainer_QueryAccountTitle_String"),
    r(c"LobbyContainer", c"QueryAccountDetails", EeWonResKind::String, c"LobbyContainer_QueryAccountDetails_String"),
    r(c"LobbyContainer", c"UpdateAccountTitle", EeWonResKind::String, c"LobbyContainer_UpdateAccountTitle_String"),
    r(c"LobbyContainer", c"UpdateAccountDetails", EeWonResKind::String, c"LobbyContainer_UpdateAccountDetails_String"),
    r(c"LobbyContainer", c"LoginTitle", EeWonResKind::String, c"LobbyContainer_LoginTitle_String"),
    r(c"LobbyContainer", c"LoginDetails", EeWonResKind::String, c"LobbyContainer_LoginDetails_String"),
    r(c"LobbyContainer", c"GettingRoomsTitle", EeWonResKind::String, c"LobbyContainer_GettingRoomsTitle_String"),
    r(c"LobbyContainer", c"GettingRoomsDetails", EeWonResKind::String, c"LobbyContainer_GettingRoomsDetails_String"),
    r(
        c"LobbyContainer",
        c"VersionOutOfDataTitle",
        EeWonResKind::String,
        c"LobbyContainer_VersionOutOfDataTitle_String",
    ),
    r(
        c"LobbyContainer",
        c"VersionOutOfDataDetails",
        EeWonResKind::String,
        c"LobbyContainer_VersionOutOfDataDetails_String",
    ),
    r(c"LobbyGameStatus", c"Success", EeWonResKind::String, c"LobbyGameStatus_Success_String"),
    r(c"LobbyGameStatus", c"GameFull", EeWonResKind::String, c"LobbyGameStatus_GameFull_String"),
    r(c"LobbyGameStatus", c"GameInProgress", EeWonResKind::String, c"LobbyGameStatus_GameInProgress_String"),
    r(c"LobbyGameStatus", c"UnpackFailure", EeWonResKind::String, c"LobbyGameStatus_UnpackFailure_String"),
    r(c"LobbyGameStatus", c"NotInvited", EeWonResKind::String, c"LobbyGameStatus_NotInvited_String"),
    r(c"LobbyGameStatus", c"CaptainRejectedYou", EeWonResKind::String, c"LobbyGameStatus_CaptainRejectedYou_String"),
    r(c"LobbyGameStatus", c"InvalidPassword", EeWonResKind::String, c"LobbyGameStatus_InvalidPassword_String"),
    r(c"LobbyGameStatus", c"DuplicateName", EeWonResKind::String, c"LobbyGameStatus_DuplicateName_String"),
    r(c"LobbyOptions", c"DefaultName", EeWonResKind::String, c"LobbyOptions_DefaultName_String"),
    r(c"LobbyOptions", c"CheckingAddress", EeWonResKind::String, c"LobbyOptions_CheckingAddress_String"),
    r(c"LobbyOptions", c"AddressUnavailable", EeWonResKind::String, c"LobbyOptions_AddressUnavailable_String"),
    r(c"RoomCtrl", c"QueryingServer", EeWonResKind::String, c"RoomCtrl_QueryingServer_String"),
    r(c"RoomCtrl", c"Password", EeWonResKind::Image, c"RoomCtrl_Password_Image"),
    r(c"RoomLabelCtrl", c"LabelPrefix", EeWonResKind::String, c"RoomLabelCtrl_LabelPrefix_String"),
    r(c"RoomLabelCtrl", c"LabelServer", EeWonResKind::String, c"RoomLabelCtrl_LabelServer_String"),
    r(c"RoomLabelCtrl", c"LabelUser", EeWonResKind::String, c"RoomLabelCtrl_LabelUser_String"),
    r(c"RoomLabelCtrl", c"LabelUsers", EeWonResKind::String, c"RoomLabelCtrl_LabelUsers_String"),
    r(c"RoomLabelCtrl", c"LabelDisconnected", EeWonResKind::String, c"RoomLabelCtrl_LabelDisconnected_String"),
    r(c"RoutingLogic", c"GetClientListTitle", EeWonResKind::String, c"RoutingLogic_GetClientListTitle_String"),
    r(c"RoutingLogic", c"GetClientListDetails", EeWonResKind::String, c"RoutingLogic_GetClientListDetails_String"),
    r(c"RoutingLogic", c"GetGroupListTitle", EeWonResKind::String, c"RoutingLogic_GetGroupListTitle_String"),
    r(c"RoutingLogic", c"GetGroupListDetails", EeWonResKind::String, c"RoutingLogic_GetGroupListDetails_String"),
    r(c"RoutingLogic", c"GameDissolvedTitle", EeWonResKind::String, c"RoutingLogic_GameDissolvedTitle_String"),
    r(c"RoutingLogic", c"GameDissolvedDetails", EeWonResKind::String, c"RoutingLogic_GameDissolvedDetails_String"),
    r(c"RoutingLogic", c"NoServersTitle", EeWonResKind::String, c"RoutingLogic_NoServersTitle_String"),
    r(c"RoutingLogic", c"NoServersDetails", EeWonResKind::String, c"RoutingLogic_NoServersDetails_String"),
    r(c"RoutingLogic", c"TooManyFriendsTitle", EeWonResKind::String, c"RoutingLogic_TooManyFriendsTitle_String"),
    r(c"RoutingLogic", c"TooManyFriendsDetails", EeWonResKind::String, c"RoutingLogic_TooManyFriendsDetails_String"),
    r(c"RoutingLogic", c"AlreadyJoinedTitle", EeWonResKind::String, c"RoutingLogic_AlreadyJoinedTitle_String"),
    r(c"RoutingLogic", c"AlreadyInGame", EeWonResKind::String, c"RoutingLogic_AlreadyInGame_String"),
    r(c"RoutingLogic", c"AlreadyInRoom", EeWonResKind::String, c"RoutingLogic_AlreadyInRoom_String"),
    r(c"RoutingLogic", c"JoinGroupTitle", EeWonResKind::String, c"RoutingLogic_JoinGroupTitle_String"),
    r(c"RoutingLogic", c"JoinGroupDetails", EeWonResKind::String, c"RoutingLogic_JoinGroupDetails_String"),
    r(c"RoutingLogic", c"ConnectTitle", EeWonResKind::String, c"RoutingLogic_ConnectTitle_String"),
    r(c"RoutingLogic", c"ConnectDetails", EeWonResKind::String, c"RoutingLogic_ConnectDetails_String"),
    r(c"RoutingLogic", c"RegisterTitle", EeWonResKind::String, c"RoutingLogic_RegisterTitle_String"),
    r(c"RoutingLogic", c"RegisterDetails", EeWonResKind::String, c"RoutingLogic_RegisterDetails_String"),
    r(c"RoutingLogic", c"QueryGroupsTitle", EeWonResKind::String, c"RoutingLogic_QueryGroupsTitle_String"),
    r(c"RoutingLogic", c"QueryGroupsDetails", EeWonResKind::String, c"RoutingLogic_QueryGroupsDetails_String"),
    r(c"RoutingLogic", c"CreateGroupTitle", EeWonResKind::String, c"RoutingLogic_CreateGroupTitle_String"),
    r(c"RoutingLogic", c"CreateGroupDetails", EeWonResKind::String, c"RoutingLogic_CreateGroupDetails_String"),
    r(c"RoutingLogic", c"GetBadUsersTitle", EeWonResKind::String, c"RoutingLogic_GetBadUsersTitle_String"),
    r(c"RoutingLogic", c"GetBadUsersDetails", EeWonResKind::String, c"RoutingLogic_GetBadUsersDetails_String"),
    r(c"RoutingLogic", c"DisconnectedTitle", EeWonResKind::String, c"RoutingLogic_DisconnectedTitle_String"),
    r(c"RoutingLogic", c"DisconnectedDetails", EeWonResKind::String, c"RoutingLogic_DisconnectedDetails_String"),
    r(c"RoutingLogic", c"AskingCaptainTitle", EeWonResKind::String, c"RoutingLogic_AskingCaptainTitle_String"),
    r(c"RoutingLogic", c"AskingCaptainDetails", EeWonResKind::String, c"RoutingLogic_AskingCaptainDetails_String"),
    r(c"RoutingLogic", c"CollectingPingsTitle", EeWonResKind::String, c"RoutingLogic_CollectingPingsTitle_String"),
    r(c"RoutingLogic", c"CollectingPingsDetails", EeWonResKind::String, c"RoutingLogic_CollectingPingsDetails_String"),
    r(c"RoutingLogic", c"GettingGameListTitle", EeWonResKind::String, c"RoutingLogic_GettingGameListTitle_String"),
    r(c"RoutingLogic", c"GettingGameListDetails", EeWonResKind::String, c"RoutingLogic_GettingGameListDetails_String"),
    r(c"RoutingLogic", c"MuteClientTitle", EeWonResKind::String, c"RoutingLogic_MuteClientTitle_String"),
    r(c"RoutingLogic", c"UnmuteClientTitle", EeWonResKind::String, c"RoutingLogic_UnmuteClientTitle_String"),
    r(c"RoutingLogic", c"BanClientTitle", EeWonResKind::String, c"RoutingLogic_BanClientTitle_String"),
    r(c"RoutingLogic", c"KickClientTitle", EeWonResKind::String, c"RoutingLogic_KickClientTitle_String"),
    r(c"RoutingLogic", c"ModerateDetails", EeWonResKind::String, c"RoutingLogic_ModerateDetails_String"),
    r(c"RoutingLogic", c"FriendNotFoundTitle", EeWonResKind::String, c"RoutingLogic_FriendNotFoundTitle_String"),
    r(c"RoutingLogic", c"FriendNotFoundDetails", EeWonResKind::String, c"RoutingLogic_FriendNotFoundDetails_String"),
    r(c"RoutingLogic", c"ClientNotFound", EeWonResKind::String, c"RoutingLogic_ClientNotFound_String"),
    r(c"RoutingLogic", c"ClientAmbiguous", EeWonResKind::String, c"RoutingLogic_ClientAmbiguous_String"),
    r(c"RoutingLogic", c"InvalidCommand", EeWonResKind::String, c"RoutingLogic_InvalidCommand_String"),
    r(c"RoutingLogic", c"RequireName", EeWonResKind::String, c"RoutingLogic_RequireName_String"),
    r(c"RoutingLogic", c"BadTimeSpec", EeWonResKind::String, c"RoutingLogic_BadTimeSpec_String"),
    r(c"RoutingLogic", c"Error", EeWonResKind::String, c"RoutingLogic_Error_String"),
    r(c"RoutingLogic", c"NotCaptain", EeWonResKind::String, c"RoutingLogic_NotCaptain_String"),
    r(c"ServerListCtrl", c"Pinging", EeWonResKind::String, c"ServerListCtrl_Pinging_String"),
    r(c"ServerListCtrl", c"PingFailed", EeWonResKind::String, c"ServerListCtrl_PingFailed_String"),
    r(c"ServerListCtrl", c"Querying", EeWonResKind::String, c"ServerListCtrl_Querying_String"),
    r(c"ServerListCtrl", c"QueryFailed", EeWonResKind::String, c"ServerListCtrl_QueryFailed_String"),
    r(c"ServerListCtrl", c"ListSummary", EeWonResKind::String, c"ServerListCtrl_ListSummary_String"),
    r(c"ServerListCtrl", c"ListPingSummary", EeWonResKind::String, c"ServerListCtrl_ListPingSummary_String"),
    r(c"ServerListCtrl", c"RefreshList", EeWonResKind::String, c"ServerListCtrl_RefreshList_String"),
    r(c"ServerListCtrl", c"StopRefresh", EeWonResKind::String, c"ServerListCtrl_StopRefresh_String"),
    r(c"ServerListCtrl", c"NoFilter", EeWonResKind::String, c"ServerListCtrl_NoFilter_String"),
    r(c"ServerListCtrl", c"AddRemove", EeWonResKind::String, c"ServerListCtrl_AddRemove_String"),
    r(c"ServerListCtrl", c"Add", EeWonResKind::String, c"ServerListCtrl_Add_String"),
    r(c"ServerListCtrl", c"Remove", EeWonResKind::String, c"ServerListCtrl_Remove_String"),
    r(c"ServerListCtrl", c"FullFilter", EeWonResKind::String, c"ServerListCtrl_FullFilter_String"),
    r(c"ServerListCtrl", c"NotFullFilter", EeWonResKind::String, c"ServerListCtrl_NotFullFilter_String"),
    r(c"ServerListCtrl", c"OpenFilter", EeWonResKind::String, c"ServerListCtrl_OpenFilter_String"),
    r(c"ServerListCtrl", c"PingFailed", EeWonResKind::Image, c"ServerListCtrl_PingFailed_Image"),
    r(c"ServerListCtrl", c"GameExpanded", EeWonResKind::Image, c"ServerListCtrl_GameExpanded_Image"),
    r(c"ServerListCtrl", c"GameNotExpanded", EeWonResKind::Image, c"ServerListCtrl_GameNotExpanded_Image"),
    r(c"ServerListCtrl", c"GameAreInvited", EeWonResKind::Image, c"ServerListCtrl_GameAreInvited_Image"),
    r(c"ServerListCtrl", c"GameNone", EeWonResKind::Image, c"ServerListCtrl_GameNone_Image"),
    r(c"ServerListCtrl", c"GameAskToJoin", EeWonResKind::Image, c"ServerListCtrl_GameAskToJoin_Image"),
    r(c"ServerListCtrl", c"GameHasPassword", EeWonResKind::Image, c"ServerListCtrl_GameHasPassword_Image"),
    r(c"ServerListCtrl", c"GameNotInvited", EeWonResKind::Image, c"ServerListCtrl_GameNotInvited_Image"),
    r(c"ServerListCtrl", c"GameInProgress", EeWonResKind::Image, c"ServerListCtrl_GameInProgress_Image"),
    r(c"ServerListCtrl", c"SkillOpen", EeWonResKind::Image, c"ServerListCtrl_SkillOpen_Image"),
    r(c"ServerListCtrl", c"SkillNovice", EeWonResKind::Image, c"ServerListCtrl_SkillNovice_Image"),
    r(c"ServerListCtrl", c"SkillIntermediate", EeWonResKind::Image, c"ServerListCtrl_SkillIntermediate_Image"),
    r(c"ServerListCtrl", c"SkillAdvanced", EeWonResKind::Image, c"ServerListCtrl_SkillAdvanced_Image"),
    r(c"ServerListCtrl", c"SkillExpert", EeWonResKind::Image, c"ServerListCtrl_SkillExpert_Image"),
    r(c"ServerOptionsCtrl", c"Connect", EeWonResKind::String, c"ServerOptionsCtrl_Connect_String"),
    r(c"ServerOptionsCtrl", c"RefreshServer", EeWonResKind::String, c"ServerOptionsCtrl_RefreshServer_String"),
    r(c"ServerOptionsCtrl", c"HideDetails", EeWonResKind::String, c"ServerOptionsCtrl_HideDetails_String"),
    r(c"ServerOptionsCtrl", c"ShowDetails", EeWonResKind::String, c"ServerOptionsCtrl_ShowDetails_String"),
    r(c"ServerOptionsCtrl", c"ResfreshList", EeWonResKind::String, c"ServerOptionsCtrl_ResfreshList_String"),
    r(c"StagingLogic", c"DisconnectedTitle", EeWonResKind::String, c"StagingLogic_DisconnectedTitle_String"),
    r(c"StagingLogic", c"DisconnectedDetails", EeWonResKind::String, c"StagingLogic_DisconnectedDetails_String"),
    r(c"StagingLogic", c"BannedTitle", EeWonResKind::String, c"StagingLogic_BannedTitle_String"),
    r(c"StagingLogic", c"BannedDetails", EeWonResKind::String, c"StagingLogic_BannedDetails_String"),
    r(c"StagingLogic", c"KickedTitle", EeWonResKind::String, c"StagingLogic_KickedTitle_String"),
    r(c"StagingLogic", c"KickedDetails", EeWonResKind::String, c"StagingLogic_KickedDetails_String"),
    r(c"UserListCtrl", c"Ignore", EeWonResKind::String, c"UserListCtrl_Ignore_String"),
    r(c"UserListCtrl", c"Unignore", EeWonResKind::String, c"UserListCtrl_Unignore_String"),
    r(c"UserListCtrl", c"Normal", EeWonResKind::Image, c"UserListCtrl_Normal_Image"),
    r(c"UserListCtrl", c"Away", EeWonResKind::Image, c"UserListCtrl_Away_Image"),
    r(c"UserListCtrl", c"Admin", EeWonResKind::Image, c"UserListCtrl_Admin_Image"),
    r(c"UserListCtrl", c"Moderator", EeWonResKind::Image, c"UserListCtrl_Moderator_Image"),
    r(c"UserListCtrl", c"Captain", EeWonResKind::Image, c"UserListCtrl_Captain_Image"),
    r(c"UserListCtrl", c"Muted", EeWonResKind::Image, c"UserListCtrl_Muted_Image"),
    r(c"UserListCtrl", c"Ignored", EeWonResKind::Image, c"UserListCtrl_Ignored_Image"),
    r(c"UserListCtrl", c"Blocked", EeWonResKind::Image, c"UserListCtrl_Blocked_Image"),
    r(c"WONStatus", c"Success", EeWonResKind::String, c"WONStatus_Success_String"),
    r(c"WONStatus", c"Killed", EeWonResKind::String, c"WONStatus_Killed_String"),
    r(c"WONStatus", c"TimedOut", EeWonResKind::String, c"WONStatus_TimedOut_String"),
    r(c"WONStatus", c"InvalidAddress", EeWonResKind::String, c"WONStatus_InvalidAddress_String"),
    r(c"WONStatus", c"GeneralFailure", EeWonResKind::String, c"WONStatus_GeneralFailure_String"),
    r(c"WONStatus", c"AuthFailure", EeWonResKind::String, c"WONStatus_AuthFailure_String"),
    r(c"WONStatus", c"FTPFailure", EeWonResKind::String, c"WONStatus_FTPFailure_String"),
    r(c"WONStatus", c"HTTPFailure", EeWonResKind::String, c"WONStatus_HTTPFailure_String"),
    r(c"WONStatus", c"MOTDFailure", EeWonResKind::String, c"WONStatus_MOTDFailure_String"),
    r(c"WONStatus", c"RoutingFailure", EeWonResKind::String, c"WONStatus_RoutingFailure_String"),
    r(c"WONStatus", c"GameSpyFailure", EeWonResKind::String, c"WONStatus_GameSpyFailure_String"),
    r(c"WONStatus", c"DirFailure", EeWonResKind::String, c"WONStatus_DirFailure_String"),
    r(c"WONStatus", c"ChatFailure", EeWonResKind::String, c"WONStatus_ChatFailure_String"),
    r(c"WONStatus", c"DatabaseFailure", EeWonResKind::String, c"WONStatus_DatabaseFailure_String"),
    r(c"WONStatus", c"NotAllowed", EeWonResKind::String, c"WONStatus_NotAllowed_String"),
    r(c"WONStatus", c"NotAuthorized", EeWonResKind::String, c"WONStatus_NotAuthorized_String"),
    r(c"WONStatus", c"BehindFirewall", EeWonResKind::String, c"WONStatus_BehindFirewall_String"),
    r(c"WONStatus", c"ExpiredCertificate", EeWonResKind::String, c"WONStatus_ExpiredCertificate_String"),
    r(c"WONStatus", c"InvalidCDKey", EeWonResKind::String, c"WONStatus_InvalidCDKey_String"),
    r(c"WONStatus", c"CDKeyBanned", EeWonResKind::String, c"WONStatus_CDKeyBanned_String"),
    r(c"WONStatus", c"CDKeyInUse", EeWonResKind::String, c"WONStatus_CDKeyInUse_String"),
    r(c"WONStatus", c"CRCFailed", EeWonResKind::String, c"WONStatus_CRCFailed_String"),
    r(c"WONStatus", c"UserExists", EeWonResKind::String, c"WONStatus_UserExists_String"),
    r(c"WONStatus", c"UserNotFound", EeWonResKind::String, c"WONStatus_UserNotFound_String"),
    r(c"WONStatus", c"BadPassword", EeWonResKind::String, c"WONStatus_BadPassword_String"),
    r(c"WONStatus", c"InvalidUserName", EeWonResKind::String, c"WONStatus_InvalidUserName_String"),
    r(c"WONStatus", c"BadCommunity", EeWonResKind::String, c"WONStatus_BadCommunity_String"),
    r(c"WONStatus", c"NotInCommunity", EeWonResKind::String, c"WONStatus_NotInCommunity_String"),
    r(c"WONStatus", c"UserSeqInUse", EeWonResKind::String, c"WONStatus_UserSeqInUse_String"),
    r(c"WONStatus", c"BlankNamesNotAllowed", EeWonResKind::String, c"WONStatus_BlankNamesNotAllowed_String"),
    r(c"WONStatus", c"CaptainRejectedYou", EeWonResKind::String, c"WONStatus_CaptainRejectedYou_String"),
    r(c"WONStatus", c"ClientAlreadyBanned", EeWonResKind::String, c"WONStatus_ClientAlreadyBanned_String"),
    r(c"WONStatus", c"ClientAlreadyInGroup", EeWonResKind::String, c"WONStatus_ClientAlreadyInGroup_String"),
    r(c"WONStatus", c"ClientAlreadyMuted", EeWonResKind::String, c"WONStatus_ClientAlreadyMuted_String"),
    r(c"WONStatus", c"ClientBanned", EeWonResKind::String, c"WONStatus_ClientBanned_String"),
    r(c"WONStatus", c"ClientDoesNotExist", EeWonResKind::String, c"WONStatus_ClientDoesNotExist_String"),
    r(c"WONStatus", c"ClientNotBanned", EeWonResKind::String, c"WONStatus_ClientNotBanned_String"),
    r(c"WONStatus", c"ClientNotInGroup", EeWonResKind::String, c"WONStatus_ClientNotInGroup_String"),
    r(c"WONStatus", c"ClientNotInvited", EeWonResKind::String, c"WONStatus_ClientNotInvited_String"),
    r(c"WONStatus", c"ClientNotMuted", EeWonResKind::String, c"WONStatus_ClientNotMuted_String"),
    r(c"WONStatus", c"ConnectFailure", EeWonResKind::String, c"WONStatus_ConnectFailure_String"),
    r(c"WONStatus", c"GroupAlreadyClaimed", EeWonResKind::String, c"WONStatus_GroupAlreadyClaimed_String"),
    r(c"WONStatus", c"GroupAlreadyExists", EeWonResKind::String, c"WONStatus_GroupAlreadyExists_String"),
    r(c"WONStatus", c"GroupClosed", EeWonResKind::String, c"WONStatus_GroupClosed_String"),
    r(c"WONStatus", c"GroupDeleted", EeWonResKind::String, c"WONStatus_GroupDeleted_String"),
    r(c"WONStatus", c"GroupDoesNotExist", EeWonResKind::String, c"WONStatus_GroupDoesNotExist_String"),
    r(c"WONStatus", c"GroupFull", EeWonResKind::String, c"WONStatus_GroupFull_String"),
    r(c"WONStatus", c"GuestNamesReserved", EeWonResKind::String, c"WONStatus_GuestNamesReserved_String"),
    r(c"WONStatus", c"InvalidPassword", EeWonResKind::String, c"WONStatus_InvalidPassword_String"),
    r(c"WONStatus", c"MustBeAdmin", EeWonResKind::String, c"WONStatus_MustBeAdmin_String"),
    r(c"WONStatus", c"MustBeCaptain", EeWonResKind::String, c"WONStatus_MustBeCaptain_String"),
    r(c"WONStatus", c"MustBeCaptainOrModerator", EeWonResKind::String, c"WONStatus_MustBeCaptainOrModerator_String"),
    r(c"WONStatus", c"MustBeModerator", EeWonResKind::String, c"WONStatus_MustBeModerator_String"),
    r(c"WONStatus", c"ServerFull", EeWonResKind::String, c"WONStatus_ServerFull_String"),
    r(c"WONStatus", c"GroupNameExceedsMaximum", EeWonResKind::String, c"WONStatus_GroupNameExceedsMaximum_String"),
    r(c"WONStatus", c"JoinCanceled", EeWonResKind::String, c"WONStatus_JoinCanceled_String"),
    r(c"WONStatus", c"Throttled", EeWonResKind::String, c"WONStatus_Throttled_String"),
    r(c"WONStatus", c"KeyNotUsed", EeWonResKind::String, c"WONStatus_KeyNotUsed_String"),
    r(c"WONStatus", c"EMailPasswordDuplication", EeWonResKind::String, c"WONStatus_EMailPasswordDuplication_String"),
    r(c"WONStatus", c"AccountCreateDisabled", EeWonResKind::String, c"WONStatus_AccountCreateDisabled_String"),
    r(c"WONStatus", c"AgeNotOldEnough", EeWonResKind::String, c"WONStatus_AgeNotOldEnough_String"),
    r(c"WONStatus", c"ItemHasDependencies", EeWonResKind::String, c"WONStatus_ItemHasDependencies_String"),
    r(c"WONStatus", c"OutOfDate", EeWonResKind::String, c"WONStatus_OutOfDate_String"),
    r(c"WONStatus", c"OutOfDateNoUpdate", EeWonResKind::String, c"WONStatus_OutOfDateNoUpdate_String"),
    r(c"WONStatus", c"ValidNotLatest", EeWonResKind::String, c"WONStatus_ValidNotLatest_String"),
    r(c"WONStatus", c"DataAlreadyExists", EeWonResKind::String, c"WONStatus_DataAlreadyExists_String"),
    r(c"WONStatus", c"DBError", EeWonResKind::String, c"WONStatus_DBError_String"),
    r(c"WONStatus", c"ConnRefused", EeWonResKind::String, c"WONStatus_ConnRefused_String"),
];

/// The lobby's resources by name, in the table's order: `EeWonLobbyRes::X as usize` is the row of global `X`
/// (the C++ keeps one slot per row, `gLobbyResources`, read through `LOBBY_STRING(X)` / `LOBBY_IMAGE(X)` /
/// `LOBBY_SOUND(X)`: the original's 469 named globals and their ids).
#[repr(u32)]
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyRes {
    LobbyGlobal_Cancel_String = 0,
    LobbyGlobal_Lan_String,
    LobbyGlobal_No_String,
    LobbyGlobal_OK_String,
    LobbyGlobal_Yes_String,
    LobbyGlobal_QuickPlay_String,
    LobbyGlobal_Searching_Image,
    LobbyGlobal_Firewall_Image,
    LobbyGlobal_ButtonClick_Sound,
    LobbyGlobal_LobbyMusic_Sound,
    LobbyGlobal_AllReady_Sound,
    LobbyGlobal_AllNotReady_Sound,
    LobbyGlobal_AskToJoinRecv_Sound,
    LobbyGlobal_Error_Sound,
    LobbyGlobal_FriendJoined_Sound,
    LobbyGlobal_FriendLeft_Sound,
    LobbyGlobal_InviteRecv_Sound,
    LobbyGlobal_PlayerJoined_Sound,
    LobbyGlobal_SierraLogon_Sound,
    LobbyGlobal_WhisperRecv_Sound,
    AccountLogic_InvalidCDKeyTitle_String,
    AccountLogic_InvalidCDKeyDetails_String,
    AddFriendDialog_StatusTitle_String,
    AddFriendDialog_StatusDetails_String,
    AdminActionDialog_Warn_String,
    AdminActionDialog_Mute_String,
    AdminActionDialog_UnMute_String,
    AdminActionDialog_Kick_String,
    AdminActionDialog_Ban_String,
    AdminActionDialog_ExplanationOpt_String,
    AdminActionDialog_ExplanationReq_String,
    BadUserDialog_OneDay_String,
    BadUserDialog_OneHour_String,
    BadUserDialog_OneMinute_String,
    BadUserDialog_OneSecond_String,
    BadUserDialog_XDays_String,
    BadUserDialog_XHours_String,
    BadUserDialog_XMinutes_String,
    BadUserDialog_XSeconds_String,
    BadUserDialog_Infinite_String,
    ChatCommandLogic_Whisper_String,
    ChatCommandLogic_Block_String,
    ChatCommandLogic_Emote_String,
    ChatCommandLogic_Ignore_String,
    ChatCommandLogic_Away_String,
    ChatCommandLogic_Invite_String,
    ChatCommandLogic_Uninvite_String,
    ChatCommandLogic_Reply_String,
    ChatCommandLogic_Clear_String,
    ChatCommandLogic_Help_String,
    ChatCommandLogic_ShowTeam_String,
    ChatCommandLogic_Moderator_String,
    ChatCommandLogic_ServerMute_String,
    ChatCommandLogic_ServerBan_String,
    ChatCommandLogic_Mute_String,
    ChatCommandLogic_Ban_String,
    ChatCommandLogic_Unmute_String,
    ChatCommandLogic_ServerUnmute_String,
    ChatCommandLogic_Unban_String,
    ChatCommandLogic_ServerUnban_String,
    ChatCommandLogic_Alert_String,
    ChatCommandLogic_Warn_String,
    ChatCommandLogic_HelpHeader_String,
    ChatCommandLogic_HelpHelp_String,
    ChatCommandLogic_ShowTeamHelp_String,
    ChatCommandLogic_WhisperHelp_String,
    ChatCommandLogic_BlockHelp_String,
    ChatCommandLogic_IgnoreHelp_String,
    ChatCommandLogic_ReplyHelp_String,
    ChatCommandLogic_EmoteHelp_String,
    ChatCommandLogic_AwayHelp_String,
    ChatCommandLogic_ClearHelp_String,
    ChatCommandLogic_InviteHelp_String,
    ChatCommandLogic_UninviteHelp_String,
    ChatCommandLogic_MuteHelp_String,
    ChatCommandLogic_UnmuteHelp_String,
    ChatCommandLogic_BanHelp_String,
    ChatCommandLogic_UnbanHelp_String,
    ChatCommandLogic_ModeratorHelp_String,
    ChatCommandLogic_ServerMuteHelp_String,
    ChatCommandLogic_ServerUnmuteHelp_String,
    ChatCommandLogic_ServerBanHelp_String,
    ChatCommandLogic_ServerUnbanHelp_String,
    ChatCommandLogic_AlertHelp_String,
    ChatCommandLogic_WarnHelp_String,
    ChatCtrl_NormalChat_String,
    ChatCtrl_Emote_String,
    ChatCtrl_TeamChat_String,
    ChatCtrl_TeamEmote_String,
    ChatCtrl_YouWhisperToYourself_String,
    ChatCtrl_YouWhisper_String,
    ChatCtrl_SomeoneWhispersToYou_String,
    ChatCtrl_YouWarnSomeone_String,
    ChatCtrl_YouWarnYourself_String,
    ChatCtrl_SomeoneWarnsYou_String,
    ChatCtrl_SomeoneWarnsSomeone_String,
    ChatCtrl_EnteringRoom_String,
    ChatCtrl_LeavingRoom_String,
    ChatCtrl_Disconnected_String,
    ChatCtrl_YouWereKicked_String,
    ChatCtrl_YouWereBannedMinute_String,
    ChatCtrl_YouWereBannedMinutes_String,
    ChatCtrl_YouWereBannedHour_String,
    ChatCtrl_YouWereBannedHours_String,
    ChatCtrl_YouWereBannedDay_String,
    ChatCtrl_YouWereBannedDays_String,
    ChatCtrl_YouWereBannedIndefinitely_String,
    ChatCtrl_SomeoneWasKicked_String,
    ChatCtrl_SomeoneWasBannedMinute_String,
    ChatCtrl_SomeoneWasBannedMinutes_String,
    ChatCtrl_SomeoneWasBannedHour_String,
    ChatCtrl_SomeoneWasBannedHours_String,
    ChatCtrl_SomeoneWasBannedDay_String,
    ChatCtrl_SomeoneWasBannedDays_String,
    ChatCtrl_SomeoneWasBannedIndefinitely_String,
    ChatCtrl_YouWereUnmuted_String,
    ChatCtrl_YouWereMutedMinute_String,
    ChatCtrl_YouWereMutedMinutes_String,
    ChatCtrl_YouWereMutedHour_String,
    ChatCtrl_YouWereMutedHours_String,
    ChatCtrl_YouWereMutedDay_String,
    ChatCtrl_YouWereMutedDays_String,
    ChatCtrl_YouWereMutedIndefinitely_String,
    ChatCtrl_SomeoneWasUnmuted_String,
    ChatCtrl_SomeoneWasMutedMinute_String,
    ChatCtrl_SomeoneWasMutedMinutes_String,
    ChatCtrl_SomeoneWasMutedHour_String,
    ChatCtrl_SomeoneWasMutedHours_String,
    ChatCtrl_SomeoneWasMutedDay_String,
    ChatCtrl_SomeoneWasMutedDays_String,
    ChatCtrl_SomeoneWasMutedIndefinitely_String,
    ChatCtrl_ModeratorComment_String,
    ChatCtrl_AlertComment_String,
    ChatCtrl_ServerAlert_String,
    ChatCtrl_ServerShutdownStartedMinute_String,
    ChatCtrl_ServerShutdownStartedMinutes_String,
    ChatCtrl_ServerShutdownStartedHour_String,
    ChatCtrl_ServerShutdownStartedHours_String,
    ChatCtrl_ServerShutdownStartedDay_String,
    ChatCtrl_ServerShutdownStartedDays_String,
    ChatCtrl_ServerShutdownAborted_String,
    ChatCtrl_SomeoneInvitesYou_String,
    ChatCtrl_SomeoneUninvitesYou_String,
    ChatCtrl_YouInviteSomeone_String,
    ChatCtrl_YouUninviteSomeone_String,
    ChatCtrl_SomeoneInvitesYouExpl_String,
    ChatCtrl_SomeoneUninvitesYouExpl_String,
    ChatCtrl_YouInviteSomeoneExpl_String,
    ChatCtrl_YouUninviteSomeoneExpl_String,
    ChatCtrl_Accept_String,
    ChatCtrl_Reject_String,
    ChatCtrl_SomeoneAsksToJoin_String,
    ChatCtrl_SomeoneAsksToJoinExpl_String,
    ChatCtrl_ClientNotOnServer_String,
    ChatCtrl_ClientInGame_String,
    ChatCtrl_ClientInChat_String,
    ChatCtrl_ClientInGameAndChat_String,
    ChatCtrl_ClientIsAnonymous_String,
    ChatCtrl_FriendIsChatting_String,
    ChatCtrl_FriendIsInGameStaging_String,
    ChatCtrl_FriendIsPlaying_String,
    ChatCtrl_FriendIsOn_String,
    ChatCtrl_FriendIsNotOnline_String,
    ChatCtrl_PlayerKicked_String,
    ChatCtrl_PlayerBanned_String,
    ChatCtrl_FriendJoined_String,
    ChatCtrl_FriendLeft_String,
    ChatCtrl_TeamMemberJoined_String,
    ChatCtrl_TeamMemberLeft_String,
    ChatCtrl_TeamMembers_String,
    ChatCtrl_IgnoreList_String,
    ChooseNetworkAdapterDialog_Default_String,
    ChooseNetworkAdapterDialog_Unknown_String,
    ClientOptionsCtrl_Whisper_String,
    ClientOptionsCtrl_Invite_String,
    ClientOptionsCtrl_Uninvite_String,
    ClientOptionsCtrl_AddToFriends_String,
    ClientOptionsCtrl_RemoveFromFriends_String,
    ClientOptionsCtrl_ClearAFK_String,
    ClientOptionsCtrl_SetAFK_String,
    ClientOptionsCtrl_Ignore_String,
    ClientOptionsCtrl_Unignore_String,
    ClientOptionsCtrl_Block_String,
    ClientOptionsCtrl_Unblock_String,
    ClientOptionsCtrl_Warn_String,
    ClientOptionsCtrl_Mute_String,
    ClientOptionsCtrl_UnMute_String,
    ClientOptionsCtrl_Kick_String,
    ClientOptionsCtrl_Ban_String,
    DirectConnectionOptionsCtrl_Connect_String,
    DirectConnectionOptionsCtrl_Refresh_String,
    DirectConnectionOptionsCtrl_Remove_String,
    FriendOptionsCtrl_Locate_String,
    FriendOptionsCtrl_RefreshList_String,
    FriendOptionsCtrl_RemoveFromFriends_String,
    FriendsListCtrl_Unknown_Image,
    FriendsListCtrl_NotFound_Image,
    FriendsListCtrl_InChat_Image,
    FriendsListCtrl_InGame_Image,
    GameOptionsPopup_Join_String,
    GameOptionsPopup_Ping_String,
    GameOptionsPopup_QueryDetails_String,
    GameOptionsPopup_HideDetails_String,
    GameOptionsPopup_ShowDetails_String,
    GameOptionsPopup_Remove_String,
    GameStagingCtrl_Ready_String,
    GameStagingCtrl_NotReady_String,
    GameStagingCtrl_StartGame_String,
    GameStagingCtrl_LeaveGame_String,
    GameStagingCtrl_DissolveGame_String,
    GameStagingLogic_KickedTitle_String,
    GameStagingLogic_KickedDetails_String,
    GameStagingLogic_BannedTitle_String,
    GameStagingLogic_BannedDetails_String,
    GameStagingLogic_ConnectWarningTitle1_String,
    GameStagingLogic_ConnectWarningDetails1_String,
    GameStagingLogic_ConnectWarningTitle2_String,
    GameStagingLogic_ConnectWarningDetails2_String,
    GameStagingLogic_ConnectWarningTitle3_String,
    GameStagingLogic_ConnectWarningDetails3_String,
    GameStagingLogic_NoPingReplyError_String,
    GameStagingLogic_GettingGameInfoTitle_String,
    GameStagingLogic_GettingGameInfoDetails_String,
    GameStagingLogic_JoinGameErrorTitle_String,
    GameStagingLogic_VerifyingPingTitle_String,
    GameStagingLogic_VerifyingPingDetails_String,
    GameStagingLogic_DissolveGame_String,
    GameStagingLogic_DissolveGameConfirm_String,
    GameStagingLogic_LeaveGame_String,
    GameStagingLogic_LeaveGameConfirm_String,
    GameStagingLogic_NoQuickPlayGameTitle_String,
    GameStagingLogic_NoQuickPlayGameDetails_String,
    GameUserListCtrl_Ban_String,
    GameUserListCtrl_Kick_String,
    GameUserListCtrl_Ready_Image,
    InternetQuickPlay_Welcome_String,
    InternetQuickPlay_UserWelcome_String,
    JoinResponse_Joined_String,
    JoinResponse_ServerFull_String,
    JoinResponse_InviteOnly_String,
    JoinResponse_AskToJoin_String,
    JoinResponse_GameInProgress_String,
    JoinResponse_InvalidPassword_String,
    JoinResponse_NotOnLAN_String,
    JoinResponse_Blocked_String,
    JoinResponse_Unknown_String,
    LANLogic_SocketBindError_String,
    LANLogic_SocketListenError_String,
    LANLogic_ConnectToGameTitle_String,
    LANLogic_ConnectToGameDetails_String,
    LANLogic_CheckingAddressTitle_String,
    LANLogic_CheckingAddressDetails_String,
    LANLogic_RegisterTitle_String,
    LANLogic_RegisterDetails_String,
    LANLogic_JoinFailure_String,
    LANLogic_JoinReplyError_String,
    LANLogic_InvalidSubnet_String,
    LobbyContainer_InitStart_String,
    LobbyContainer_InitFailed_String,
    LobbyContainer_CheckingVersion_String,
    LobbyContainer_QueryingServers_String,
    LobbyContainer_NoConnection_String,
    LobbyContainer_DNSLookupFailed_String,
    LobbyContainer_DirLookupFailure_String,
    LobbyContainer_VersionCheckFailure_String,
    LobbyContainer_InitComplete_String,
    LobbyContainer_NoServers_String,
    LobbyContainer_AuthServers_String,
    LobbyContainer_AccountServers_String,
    LobbyContainer_VersionServers_String,
    LobbyContainer_CreateAccountTitle_String,
    LobbyContainer_CreateAccountDetails_String,
    LobbyContainer_RetrievePasswordTitle_String,
    LobbyContainer_RetrievePasswordDetails_String,
    LobbyContainer_RetrieveUsernameTitle_String,
    LobbyContainer_RetrieveUsernameDetails_String,
    LobbyContainer_QueryAccountTitle_String,
    LobbyContainer_QueryAccountDetails_String,
    LobbyContainer_UpdateAccountTitle_String,
    LobbyContainer_UpdateAccountDetails_String,
    LobbyContainer_LoginTitle_String,
    LobbyContainer_LoginDetails_String,
    LobbyContainer_GettingRoomsTitle_String,
    LobbyContainer_GettingRoomsDetails_String,
    LobbyContainer_VersionOutOfDataTitle_String,
    LobbyContainer_VersionOutOfDataDetails_String,
    LobbyGameStatus_Success_String,
    LobbyGameStatus_GameFull_String,
    LobbyGameStatus_GameInProgress_String,
    LobbyGameStatus_UnpackFailure_String,
    LobbyGameStatus_NotInvited_String,
    LobbyGameStatus_CaptainRejectedYou_String,
    LobbyGameStatus_InvalidPassword_String,
    LobbyGameStatus_DuplicateName_String,
    LobbyOptions_DefaultName_String,
    LobbyOptions_CheckingAddress_String,
    LobbyOptions_AddressUnavailable_String,
    RoomCtrl_QueryingServer_String,
    RoomCtrl_Password_Image,
    RoomLabelCtrl_LabelPrefix_String,
    RoomLabelCtrl_LabelServer_String,
    RoomLabelCtrl_LabelUser_String,
    RoomLabelCtrl_LabelUsers_String,
    RoomLabelCtrl_LabelDisconnected_String,
    RoutingLogic_GetClientListTitle_String,
    RoutingLogic_GetClientListDetails_String,
    RoutingLogic_GetGroupListTitle_String,
    RoutingLogic_GetGroupListDetails_String,
    RoutingLogic_GameDissolvedTitle_String,
    RoutingLogic_GameDissolvedDetails_String,
    RoutingLogic_NoServersTitle_String,
    RoutingLogic_NoServersDetails_String,
    RoutingLogic_TooManyFriendsTitle_String,
    RoutingLogic_TooManyFriendsDetails_String,
    RoutingLogic_AlreadyJoinedTitle_String,
    RoutingLogic_AlreadyInGame_String,
    RoutingLogic_AlreadyInRoom_String,
    RoutingLogic_JoinGroupTitle_String,
    RoutingLogic_JoinGroupDetails_String,
    RoutingLogic_ConnectTitle_String,
    RoutingLogic_ConnectDetails_String,
    RoutingLogic_RegisterTitle_String,
    RoutingLogic_RegisterDetails_String,
    RoutingLogic_QueryGroupsTitle_String,
    RoutingLogic_QueryGroupsDetails_String,
    RoutingLogic_CreateGroupTitle_String,
    RoutingLogic_CreateGroupDetails_String,
    RoutingLogic_GetBadUsersTitle_String,
    RoutingLogic_GetBadUsersDetails_String,
    RoutingLogic_DisconnectedTitle_String,
    RoutingLogic_DisconnectedDetails_String,
    RoutingLogic_AskingCaptainTitle_String,
    RoutingLogic_AskingCaptainDetails_String,
    RoutingLogic_CollectingPingsTitle_String,
    RoutingLogic_CollectingPingsDetails_String,
    RoutingLogic_GettingGameListTitle_String,
    RoutingLogic_GettingGameListDetails_String,
    RoutingLogic_MuteClientTitle_String,
    RoutingLogic_UnmuteClientTitle_String,
    RoutingLogic_BanClientTitle_String,
    RoutingLogic_KickClientTitle_String,
    RoutingLogic_ModerateDetails_String,
    RoutingLogic_FriendNotFoundTitle_String,
    RoutingLogic_FriendNotFoundDetails_String,
    RoutingLogic_ClientNotFound_String,
    RoutingLogic_ClientAmbiguous_String,
    RoutingLogic_InvalidCommand_String,
    RoutingLogic_RequireName_String,
    RoutingLogic_BadTimeSpec_String,
    RoutingLogic_Error_String,
    RoutingLogic_NotCaptain_String,
    ServerListCtrl_Pinging_String,
    ServerListCtrl_PingFailed_String,
    ServerListCtrl_Querying_String,
    ServerListCtrl_QueryFailed_String,
    ServerListCtrl_ListSummary_String,
    ServerListCtrl_ListPingSummary_String,
    ServerListCtrl_RefreshList_String,
    ServerListCtrl_StopRefresh_String,
    ServerListCtrl_NoFilter_String,
    ServerListCtrl_AddRemove_String,
    ServerListCtrl_Add_String,
    ServerListCtrl_Remove_String,
    ServerListCtrl_FullFilter_String,
    ServerListCtrl_NotFullFilter_String,
    ServerListCtrl_OpenFilter_String,
    ServerListCtrl_PingFailed_Image,
    ServerListCtrl_GameExpanded_Image,
    ServerListCtrl_GameNotExpanded_Image,
    ServerListCtrl_GameAreInvited_Image,
    ServerListCtrl_GameNone_Image,
    ServerListCtrl_GameAskToJoin_Image,
    ServerListCtrl_GameHasPassword_Image,
    ServerListCtrl_GameNotInvited_Image,
    ServerListCtrl_GameInProgress_Image,
    ServerListCtrl_SkillOpen_Image,
    ServerListCtrl_SkillNovice_Image,
    ServerListCtrl_SkillIntermediate_Image,
    ServerListCtrl_SkillAdvanced_Image,
    ServerListCtrl_SkillExpert_Image,
    ServerOptionsCtrl_Connect_String,
    ServerOptionsCtrl_RefreshServer_String,
    ServerOptionsCtrl_HideDetails_String,
    ServerOptionsCtrl_ShowDetails_String,
    ServerOptionsCtrl_ResfreshList_String,
    StagingLogic_DisconnectedTitle_String,
    StagingLogic_DisconnectedDetails_String,
    StagingLogic_BannedTitle_String,
    StagingLogic_BannedDetails_String,
    StagingLogic_KickedTitle_String,
    StagingLogic_KickedDetails_String,
    UserListCtrl_Ignore_String,
    UserListCtrl_Unignore_String,
    UserListCtrl_Normal_Image,
    UserListCtrl_Away_Image,
    UserListCtrl_Admin_Image,
    UserListCtrl_Moderator_Image,
    UserListCtrl_Captain_Image,
    UserListCtrl_Muted_Image,
    UserListCtrl_Ignored_Image,
    UserListCtrl_Blocked_Image,
    WONStatus_Success_String,
    WONStatus_Killed_String,
    WONStatus_TimedOut_String,
    WONStatus_InvalidAddress_String,
    WONStatus_GeneralFailure_String,
    WONStatus_AuthFailure_String,
    WONStatus_FTPFailure_String,
    WONStatus_HTTPFailure_String,
    WONStatus_MOTDFailure_String,
    WONStatus_RoutingFailure_String,
    WONStatus_GameSpyFailure_String,
    WONStatus_DirFailure_String,
    WONStatus_ChatFailure_String,
    WONStatus_DatabaseFailure_String,
    WONStatus_NotAllowed_String,
    WONStatus_NotAuthorized_String,
    WONStatus_BehindFirewall_String,
    WONStatus_ExpiredCertificate_String,
    WONStatus_InvalidCDKey_String,
    WONStatus_CDKeyBanned_String,
    WONStatus_CDKeyInUse_String,
    WONStatus_CRCFailed_String,
    WONStatus_UserExists_String,
    WONStatus_UserNotFound_String,
    WONStatus_BadPassword_String,
    WONStatus_InvalidUserName_String,
    WONStatus_BadCommunity_String,
    WONStatus_NotInCommunity_String,
    WONStatus_UserSeqInUse_String,
    WONStatus_BlankNamesNotAllowed_String,
    WONStatus_CaptainRejectedYou_String,
    WONStatus_ClientAlreadyBanned_String,
    WONStatus_ClientAlreadyInGroup_String,
    WONStatus_ClientAlreadyMuted_String,
    WONStatus_ClientBanned_String,
    WONStatus_ClientDoesNotExist_String,
    WONStatus_ClientNotBanned_String,
    WONStatus_ClientNotInGroup_String,
    WONStatus_ClientNotInvited_String,
    WONStatus_ClientNotMuted_String,
    WONStatus_ConnectFailure_String,
    WONStatus_GroupAlreadyClaimed_String,
    WONStatus_GroupAlreadyExists_String,
    WONStatus_GroupClosed_String,
    WONStatus_GroupDeleted_String,
    WONStatus_GroupDoesNotExist_String,
    WONStatus_GroupFull_String,
    WONStatus_GuestNamesReserved_String,
    WONStatus_InvalidPassword_String,
    WONStatus_MustBeAdmin_String,
    WONStatus_MustBeCaptain_String,
    WONStatus_MustBeCaptainOrModerator_String,
    WONStatus_MustBeModerator_String,
    WONStatus_ServerFull_String,
    WONStatus_GroupNameExceedsMaximum_String,
    WONStatus_JoinCanceled_String,
    WONStatus_Throttled_String,
    WONStatus_KeyNotUsed_String,
    WONStatus_EMailPasswordDuplication_String,
    WONStatus_AccountCreateDisabled_String,
    WONStatus_AgeNotOldEnough_String,
    WONStatus_ItemHasDependencies_String,
    WONStatus_OutOfDate_String,
    WONStatus_OutOfDateNoUpdate_String,
    WONStatus_ValidNotLatest_String,
    WONStatus_DataAlreadyExists_String,
    WONStatus_DBError_String,
    WONStatus_ConnRefused_String,
}

/// The number of rows (`gLobbyResources`' size).
pub const EE_WON_LOBBYRES_COUNT: usize = 469;

/// The statements the table stands for, as the golden writes them: a section lookup where the section changes,
/// a read per row, then a release per row in the same order.
pub fn statements() -> Vec<String> {
    let mut out = Vec::new();
    let mut section: Option<&CStr> = None;
    for row in RESOURCES {
        if section != Some(row.section) {
            out.push(format!("config {}", row.section.to_str().unwrap_or("")));
            section = Some(row.section);
        }
        let kind = match row.kind {
            EeWonResKind::String => "String",
            EeWonResKind::Image => "Image",
            EeWonResKind::Sound => "Sound",
        };
        out.push(format!("get {kind} {} -> {}", row.key.to_str().unwrap_or(""), row.name.to_str().unwrap_or("")));
    }
    for row in RESOURCES {
        let verb = if row.kind == EeWonResKind::String { "erase" } else { "release" };
        out.push(format!("{verb} {}", row.name.to_str().unwrap_or("")));
    }
    out
}

// ---- the C ABI

/// A row for the C++: NUL-terminated texts; `new_section` when the section differs from the previous row's.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeWonResource {
    pub section: *const c_char,
    pub key: *const c_char,
    pub name: *const c_char,
    pub kind: EeWonResKind,
    pub new_section: bool,
}

#[cfg(test)]
pub(crate) fn ee_won_resource_count() -> usize {
    RESOURCES.len()
}

/// The kind of resource `res` (its row's).
#[cfg(test)]
pub(crate) fn ee_won_lobbyres_kind(res: EeWonLobbyRes) -> EeWonResKind {
    RESOURCES[res as usize].kind
}

// ---- the slots' texts: Rust-owned atomic storage for `gLobbyResources` ([mString, mImage, mSound]).

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

static SLOTS_INIT: AtomicBool = AtomicBool::new(false);
static RUST_SLOTS: [[AtomicIsize; 3]; EE_WON_LOBBYRES_COUNT] =
    [const { [const { AtomicIsize::new(0) }; 3] }; EE_WON_LOBBYRES_COUNT];

/// Marks Rust-owned storage for the lobby's resource slots as initialized.
pub fn init_rust_slots() {
    SLOTS_INIT.store(true, Ordering::Release);
}

/// Resource string `row`'s `GUIStringData*` (0 unbound or out of the table).
pub(crate) fn string_data(row: usize) -> isize {
    if !SLOTS_INIT.load(Ordering::Acquire) || row >= RESOURCES.len() {
        return 0;
    }
    RUST_SLOTS[row][0].load(Ordering::Acquire)
}

/// Resource `row`'s slot: its `mString`, a `const GUIString*` (0 unbound or out of the table).
pub(crate) fn string_slot(row: usize) -> isize {
    if !SLOTS_INIT.load(Ordering::Acquire) || row >= RESOURCES.len() {
        return 0;
    }
    &RUST_SLOTS[row][0] as *const AtomicIsize as isize
}

/// Resource `row`'s sound (its slot's `SmartPtr<Sound>`, after the string and the image; 0 unbound, out of the
/// table or none).
pub fn sound(row: usize) -> isize {
    if !SLOTS_INIT.load(Ordering::Acquire) || row >= RESOURCES.len() {
        return 0;
    }
    RUST_SLOTS[row][2].load(Ordering::Acquire)
}

/// Resource `row`'s image (its slot's `SmartPtr<Image>`, after the string; 0 unbound, out of the table or none).
pub fn image(row: usize) -> isize {
    if !SLOTS_INIT.load(Ordering::Acquire) || row >= RESOURCES.len() {
        return 0;
    }
    RUST_SLOTS[row][1].load(Ordering::Acquire)
}

/// Resource string `row`'s units (none when unbound).
pub fn text(row: usize) -> Vec<u32> {
    // SAFETY: a slot's string is a live `GUIStringData` (or NULL)
    unsafe { ee_won_gui::guistrobj::data_units(string_data(row) as *const std::ffi::c_void) }
}

/// Releases every image and sound and empties every string in `gLobbyResources` (`LobbyShutdown`).
pub(crate) fn clear_all() {
    if !SLOTS_INIT.load(Ordering::Acquire) {
        return;
    }
    let empty = ee_won_gui::guistrobj::ee_won_gstr_empty() as isize;
    for (i, row) in RESOURCES.iter().enumerate() {
        match row.kind {
            EeWonResKind::String => {
                let old = RUST_SLOTS[i][0].load(Ordering::Acquire);
                if old != empty {
                    crate::hostops::rc(true, empty);
                    RUST_SLOTS[i][0].store(empty, Ordering::Release);
                    if old != 0 {
                        crate::hostops::rc(false, old);
                    }
                }
            }
            EeWonResKind::Image => {
                let old = RUST_SLOTS[i][1].swap(0, Ordering::AcqRel);
                if old != 0 {
                    crate::hostops::rc(false, old);
                }
            }
            EeWonResKind::Sound => {
                let old = RUST_SLOTS[i][2].swap(0, Ordering::AcqRel);
                if old != 0 {
                    crate::hostops::rc(false, old);
                }
            }
        }
    }
}

// ---- the game's resource loaders (R6 WON round 54: LobbyResource_SafeGlueResources, LobbyResource_Init and
// EELobbyResource_Load were C++ over the resource table's forwards)

/// A section's resource group on the table's Rust object `table` (`SafeGetConfig`): the group's Rust object, or
/// the throw (EE_WON_THROWN, its exception in the channel).
pub(crate) fn game_section(table: *mut std::ffi::c_void, section: &CStr) -> Result<*mut std::ffi::c_void, isize> {
    use ee_won_gui::compcfg::EeWonCcCall as C;
    let s = section.to_bytes();
    let mut g: isize = 0;
    // SAFETY: the game's live table; the section's bytes; the group at `g`
    match unsafe {
        ee_won_gui::compcfg::game_call(
            table,
            C::TableSafeGetConfig,
            &mut g as *mut isize as isize,
            s.as_ptr() as isize,
            s.len() as isize,
            0,
        )
    } {
        Some(ee_won_net::exc::EE_WON_THROWN) => Err(ee_won_net::exc::EE_WON_THROWN),
        _ => Ok(ee_won_gui::compcfg::res_of(g as *mut std::ffi::c_void)),
    }
}

/// `*(GUIString*)out = group->SafeGetString(key)`: 0, or the throw.
pub(crate) fn game_read_string(res: *mut std::ffi::c_void, key: &CStr, out: isize) -> isize {
    use ee_won_gui::compcfg::EeWonCcCall as C;
    let k = key.to_bytes();
    // SAFETY: the group's live Rust object; the key's bytes; the GUIString at `out` (its old text released)
    match unsafe {
        ee_won_gui::compcfg::game_call(res, C::ResSafeGetString, out, k.as_ptr() as isize, k.len() as isize, 0)
    } {
        Some(ee_won_net::exc::EE_WON_THROWN) => ee_won_net::exc::EE_WON_THROWN,
        _ => 0,
    }
}

/// LobbyResource_SafeGlueResources: every lobby string, image and sound from its section into its slot (a section
/// looked up again where it changes, as the original's statements did).
fn glue(table: *mut std::ffi::c_void) -> isize {
    use ee_won_gui::compcfg::EeWonCcCall as C;
    let mut res = std::ptr::null_mut();
    for (i, row) in RESOURCES.iter().enumerate() {
        if i == 0 || RESOURCES[i - 1].section != row.section {
            res = match game_section(table, row.section) {
                Ok(r) => r,
                Err(t) => return t,
            };
        }
        let slot = string_slot(i);
        let r = match row.kind {
            EeWonResKind::String => game_read_string(res, row.key, slot),
            EeWonResKind::Image | EeWonResKind::Sound => {
                let k = row.key.to_bytes();
                let (d, at) = if row.kind == EeWonResKind::Image { (0, 1) } else { (2, 2) };
                let mut p: isize = 0;
                // SAFETY: the group's live Rust object; the key's bytes; the borrowed pointer at `p`
                match unsafe {
                    ee_won_gui::compcfg::game_call(
                        res,
                        C::ResSafeGetPtr,
                        &mut p as *mut isize as isize,
                        k.as_ptr() as isize,
                        k.len() as isize,
                        d,
                    )
                } {
                    Some(ee_won_net::exc::EE_WON_THROWN) => ee_won_net::exc::EE_WON_THROWN,
                    _ => {
                        // the slot's SmartPtr = p (held; the old one given back)
                        if p != 0 {
                            crate::hostops::rc(true, p);
                        }
                        let old = RUST_SLOTS[i][at].swap(p, Ordering::AcqRel);
                        if old != 0 {
                            crate::hostops::rc(false, old);
                        }
                        0
                    }
                }
            }
        };
        if r == ee_won_net::exc::EE_WON_THROWN {
            return r;
        }
    }
    0
}

/// LobbyResource_Init in the game: the loader and the control ids (lobbyids.rs's rows, in the original's order)
/// registered on the table's Rust object `table` (0: outside the game, the host's).
pub(crate) fn game_init(table: isize) {
    if table == 0 || !ee_won_gui::compobj::is_real_game() {
        return;
    }
    // SAFETY: the game's live table
    unsafe { ee_won_gui::compcfg::register_rust_glue(table as *mut std::ffi::c_void, glue) };
    for (name, id) in crate::lobbyids::CONTROL_NAMES.iter() {
        ee_won_gui::compcfg::register_control_id(name.to_bytes(), *id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_the_originals_statements() {
        let golden: Vec<&str> = include_str!("golden_resource.txt").lines().collect();
        let got = statements();
        assert_eq!(got.len(), golden.len());
        for (k, (g, w)) in got.iter().zip(&golden).enumerate() {
            assert_eq!(g, w, "statement {k}");
        }
    }

    #[test]
    fn rows() {
        assert_eq!(ee_won_resource_count(), 469);
        let names: std::collections::BTreeSet<&CStr> = RESOURCES.iter().map(|r| r.name).collect();
        assert_eq!(names.len(), RESOURCES.len(), "each global once");
        assert_eq!(RESOURCES[0].name, c"LobbyGlobal_Cancel_String");
        assert_eq!(RESOURCES[0].section, RESOURCES[1].section);
        assert!(RESOURCES.get(469).is_none());
    }

    #[test]
    fn the_enum_names_the_rows() {
        assert_eq!(EE_WON_LOBBYRES_COUNT, RESOURCES.len());
        for (i, row) in RESOURCES.iter().enumerate() {
            // SAFETY: a repr(u32) enum with the discriminants 0..469 in order
            let res: EeWonLobbyRes = unsafe { std::mem::transmute(i as u32) };
            assert_eq!(format!("{res:?}"), row.name.to_str().unwrap(), "row {i}");
            assert_eq!(ee_won_lobbyres_kind(res), row.kind);
        }
        assert_eq!(EeWonLobbyRes::LobbyGlobal_Cancel_String as usize, 0);
        assert_eq!(EeWonLobbyRes::WONStatus_ConnRefused_String as usize, 468);
    }
}
