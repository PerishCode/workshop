<script lang="ts">
import type { Chatkind, Chatprofile, Chatprofilepatch, Group, Personprofile, Personupsert } from "@workshop/client";
import { Button, Card, Field, Line, Note, Pick, Stack, Tag, Text } from "@workshop/components";
import { chatkinds, trustlabel, trusttone, type Chattype } from "../mirror";

let {
  chatid = "",
  chattype = "group",
  title = "",
  peeropen = "",
  peerprofile = null,
  chatprofile = null,
  groups = [],
  saving = false,
  errormsg = "",
  onsaveperson,
  onsavechat,
}: {
  chatid?: string;
  chattype?: Chattype;
  title?: string;
  peeropen?: string;
  peerprofile?: Personprofile | null;
  chatprofile?: Chatprofile | null;
  groups?: Group[];
  saving?: boolean;
  errormsg?: string;
  onsaveperson?: (payload: Personupsert) => void;
  onsavechat?: (payload: Chatprofilepatch) => void;
} = $props();

let name = $state("");
let nickname = $state("");
let pronoun = $state("");
let role = $state("");
let domains = $state("");
let scope = $state("");
let kind = $state<string>("team");
let purpose = $state("");
let tags = $state("");
let linked = $state("");

let lastseed = "";
let trust = $derived(chattype === "p2p" ? peerprofile?.trust : chatprofile?.trust);
let kindoptions = $derived(chatkinds.map((item) => ({ value: item.value, label: item.label })));
let groupoptions = $derived([
  { value: "", label: "未关联" },
  ...groups.map((item) => ({ value: item.id, label: item.title })),
]);

function splitcsv(raw: string): string[] {
  return [
    ...new Set(
      raw
        .split(/[,，]/)
        .map((item) => item.trim())
        .filter(Boolean),
    ),
  ];
}

function hydrate() {
  if (chattype === "p2p") {
    name = peerprofile?.name ?? title;
    nickname = peerprofile?.nickname ?? "";
    pronoun = peerprofile?.pronoun ?? "";
    role = peerprofile?.role ?? "";
    domains = (peerprofile?.domains ?? []).join(", ");
    scope = peerprofile?.collaboration_scope ?? "";
    return;
  }
  kind = chatprofile?.kind ?? "team";
  purpose = chatprofile?.purpose ?? "";
  tags = (chatprofile?.tags ?? []).join(", ");
  linked = chatprofile?.linked_group_id ?? "";
}

$effect(() => {
  const sig = `${chattype}:${chatid}:${peerprofile?.trust ?? ""}:${peerprofile?.name ?? ""}:${peerprofile?.nickname ?? ""}:${peerprofile?.pronoun ?? ""}:${peerprofile?.role ?? ""}:${(peerprofile?.domains ?? []).join(",")}:${peerprofile?.collaboration_scope ?? ""}:${chatprofile?.trust ?? ""}:${chatprofile?.kind ?? ""}:${chatprofile?.purpose ?? ""}:${(chatprofile?.tags ?? []).join(",")}:${chatprofile?.linked_group_id ?? ""}`;
  if (sig === lastseed) return;
  lastseed = sig;
  hydrate();
});

function saveperson() {
  const cleannick = nickname.trim();
  const payload: Personupsert = {
    handle: peerprofile?.handle?.trim() || undefined,
    name: name.trim() || title || "Contact",
    nickname: cleannick || null,
    clear_nickname: !cleannick && Boolean(peerprofile?.nickname),
    pronoun: pronoun.trim() || null,
    role: role.trim() || null,
    domains: splitcsv(domains),
    collaboration_scope: scope.trim() || null,
    feishu_open_id: peerprofile?.feishu_open_id ?? (peeropen || null),
    feishu_p2p_chat_id: peerprofile?.feishu_p2p_chat_id ?? (chatid || null),
    trust: "verified",
  };
  onsaveperson?.(payload);
}

function savechat() {
  const payload: Chatprofilepatch = {
    kind: (kind || null) as Chatkind | null,
    purpose: purpose.trim() || null,
    tags: splitcsv(tags),
    linked_group_id: linked.trim() || null,
    trust: "verified",
  };
  onsavechat?.(payload);
}
</script>

{#snippet profilehead()}
  <Line justify="space-between" gap="0.4rem">
    <Text kind="label">{chattype === "p2p" ? "联系人档案" : "群聊档案"}</Text>
    <Tag tone={trusttone(trust)}>{trustlabel(trust)}</Tag>
  </Line>
{/snippet}

{#snippet directform()}
  <Field label="姓名" placeholder="输入姓名" bind:value={name} />
  <Field label="昵称" placeholder="输入昵称" bind:value={nickname} />
  <Field label="代词" placeholder="如 she/her、他" bind:value={pronoun} />
  <Field label="主责" placeholder="如 Backend、Release" bind:value={role} />
  <Field label="近期活跃领域" placeholder="逗号分隔，如 infra, api" bind:value={domains} />
  <Field label="协作备注" placeholder="协作范围或偏好" multiline rows={2} bind:value={scope} />
  <Button size="sm" kind="primary" label="保存档案" busy={saving} onclick={saveperson} />
{/snippet}

{#snippet groupform()}
  <Pick label="群类型" options={kindoptions} bind:value={kind} />
  <Field label="群用途" placeholder="描述该群的核心用途" multiline rows={2} bind:value={purpose} />
  <Field label="后台标签" placeholder="逗号分隔，用于检索与注入" bind:value={tags} />
  {#if groups.length}
    <Pick label="关联组" options={groupoptions} bind:value={linked} />
  {:else}
    <Field label="关联组" placeholder="输入组 ID（可选）" bind:value={linked} />
  {/if}
  <Button size="sm" kind="primary" label="保存档案" busy={saving} onclick={savechat} />
{/snippet}

<Card compact mark={trust === "verified" ? "ok" : "neutral"}>
  <Stack gap="0.45rem">
    {@render profilehead()}
    {#if errormsg}
      <Note tone="danger">{errormsg}</Note>
    {/if}
    {#if chattype === "p2p"}
      {@render directform()}
    {:else}
      {@render groupform()}
    {/if}
  </Stack>
</Card>
