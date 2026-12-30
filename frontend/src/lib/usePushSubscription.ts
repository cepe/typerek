import { useCallback, useEffect } from 'react'
import api from '@/api/client'
import { useAuth } from '@/auth/AuthContext'

// Whether this browser can do Web Push at all. On iOS this is only true for a PWA
// added to the home screen (iOS 16.4+), not a regular Safari tab.
function browserSupportsPush(): boolean {
  return (
    typeof navigator !== 'undefined' &&
    'serviceWorker' in navigator &&
    'PushManager' in window &&
    'Notification' in window
  )
}

// applicationServerKey travels as URL-safe base64 and must be decoded to bytes.
// Typed as BufferSource (what PushManager.subscribe's applicationServerKey expects).
function urlBase64ToBytes(base64String: string): BufferSource {
  const padding = '='.repeat((4 - (base64String.length % 4)) % 4)
  const base64 = (base64String + padding).replace(/-/g, '+').replace(/_/g, '/')
  const raw = atob(base64)
  const output = new Uint8Array(raw.length)
  for (let i = 0; i < raw.length; i += 1) output[i] = raw.charCodeAt(i)
  return output
}

// Whether the subscription was made with the server's current key. If not, the browser's
// push service rejects everything the server sends to it.
export function usesKey(subscription: PushSubscription, publicKey: string): boolean {
  const used = subscription.options.applicationServerKey
  if (!used) return false
  const current = new Uint8Array(urlBase64ToBytes(publicKey) as ArrayBuffer)
  const bytes = new Uint8Array(used)
  return bytes.length === current.length && bytes.every((byte, i) => byte === current[i])
}

// Forgets the subscription both on the backend and in the browser.
async function drop(subscription: PushSubscription): Promise<void> {
  await api.delete('/push/subscriptions', { endpoint: subscription.endpoint }).catch(() => undefined)
  await subscription.unsubscribe().catch(() => undefined)
}

// Subscribes this device, unless it is already, and registers it with the backend.
async function register(registration: ServiceWorkerRegistration, publicKey: string): Promise<void> {
  let subscription = await registration.pushManager.getSubscription()
  if (subscription && !usesKey(subscription, publicKey)) {
    await drop(subscription)
    subscription = null
  }
  subscription ??= await registration.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: urlBase64ToBytes(publicKey),
  })
  await api.post('/push/subscriptions', {
    subscription: subscription.toJSON(),
    user_agent: navigator.userAgent,
  })
}

export function usePushSubscription() {
  // Without the server's key the browser can't subscribe, so push stays unavailable.
  const publicKey = useAuth().user?.vapid_public_key
  const supported = browserSupportsPush() && !!publicKey

  // Ask for permission, subscribe this device, and register it with the backend.
  // Resolves true only when the device is fully subscribed; false if unsupported or
  // the user denied permission (the caller then leaves the opt-in switched off).
  const subscribe = useCallback(async (): Promise<boolean> => {
    if (!supported) return false

    const permission = await Notification.requestPermission()
    if (permission !== 'granted') return false

    await register(await navigator.serviceWorker.ready, publicKey)
    return true
  }, [supported, publicKey])

  // Remove this device's subscription from the backend and the browser.
  const unsubscribe = useCallback(async (): Promise<void> => {
    if (!supported) return

    const registration = await navigator.serviceWorker.ready
    const subscription = await registration.pushManager.getSubscription()
    if (!subscription) return

    await drop(subscription)
  }, [supported])

  // This device's push endpoint, or null if it isn't subscribed. Drives the per-device
  // toggle state and lets the device list mark which row is the current browser.
  const currentEndpoint = useCallback(async (): Promise<string | null> => {
    if (!supported) return null
    const registration = await navigator.serviceWorker.ready
    return (await registration.pushManager.getSubscription())?.endpoint ?? null
  }, [supported])

  return { supported, subscribe, unsubscribe, currentEndpoint }
}

// On app load, if this device already granted permission and holds a subscription,
// re-register it with the backend. This handles rotation of the endpoint or of the
// server's key, and makes sure the device stays known to the server (and the account's
// push_enabled flag stays on).
// It never prompts — silent permission requests aren't allowed, so a brand-new device
// still opts in explicitly via the settings toggle.
export function usePushSync(): void {
  const publicKey = useAuth().user?.vapid_public_key

  useEffect(() => {
    if (!publicKey || !browserSupportsPush() || Notification.permission !== 'granted') return

    void (async () => {
      const registration = await navigator.serviceWorker.ready
      if (await registration.pushManager.getSubscription()) await register(registration, publicKey)
    })().catch(() => undefined)
  }, [publicKey])
}
