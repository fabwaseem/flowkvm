import { useEffect, useState } from "react";
import { ShieldAlertIcon } from "@hugeicons/core-free-icons";
import { Button, SectionTitle, SettingsCard, Stack, Tag } from "@/components/ui/fluent";
import { api, type PermissionItem } from "@/lib/api";

/**
 * Setup checklist for OS permissions (macOS privacy settings, Linux uinput). Shows only while
 * something is missing and re-checks every 2 seconds, so it disappears as soon as the user
 * grants access in System Settings.
 */
export function PermissionsCard() {
  const [items, setItems] = useState<PermissionItem[]>([]);

  useEffect(() => {
    let alive = true;
    const load = () =>
      api
        .permissions()
        .then((p) => alive && setItems(p))
        .catch(() => {});
    load();
    const t = setInterval(load, 2000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, []);

  const missing = items.filter((i) => !i.granted);
  if (missing.length === 0) return null;

  return (
    <div className="pb-2">
      <SectionTitle>Finish setting up this PC</SectionTitle>
      <Stack>
        {items.map((i) => (
          <SettingsCard key={i.id} icon={ShieldAlertIcon} title={i.title} description={i.description}>
            {i.granted ? (
              <Tag tone="success">Allowed</Tag>
            ) : i.action ? (
              <Button
                variant="accent"
                onClick={async () => {
                  await api.requestPermissions();
                  await api.openPermissionSettings(i.id);
                }}
              >
                {i.action}
              </Button>
            ) : (
              <Tag tone="warning">Needed</Tag>
            )}
          </SettingsCard>
        ))}
        {missing.some((i) => i.action) && (
          <SettingsCard
            icon={ShieldAlertIcon}
            title="Already turned on, but still shown here?"
            description="After an update, macOS can keep showing FlowKVM as allowed while no longer trusting the new version. Fix clears FlowKVM's old entries and asks again; then turn FlowKVM on in the windows that open and restart FlowKVM."
          >
            <Button
              onClick={async () => {
                await api.resetPermissions();
                await api.openPermissionSettings("accessibility");
              }}
            >
              Fix permissions
            </Button>
          </SettingsCard>
        )}
      </Stack>
    </div>
  );
}
