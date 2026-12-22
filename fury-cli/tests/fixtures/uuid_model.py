from uuid import UUID

from fury import BaseModel


class Identity(BaseModel):
    id: UUID
    previous: UUID | None
