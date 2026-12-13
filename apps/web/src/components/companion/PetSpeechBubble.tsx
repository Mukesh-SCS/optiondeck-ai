export function PetSpeechBubble({ text }: { text: string | null | undefined }) {
  if (!text) return null
  return <div className="dash-bubble">{text}</div>
}
