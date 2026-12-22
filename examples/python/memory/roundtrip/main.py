from fury import BaseModel


class User(BaseModel):
    id: int
    display_name: str


def main():
    user = User(id=9_007_199_254_740_993, display_name="Лин")
    restored = User.from_bytes(user.to_bytes())
    assert restored.id == user.id and restored.display_name == user.display_name
    restored.update_field("display_name", "Ада")
    assert User.from_bytes(restored.to_bytes()).display_name == "Ада"
    print(restored.id, restored.display_name)


if __name__ == "__main__":
    main()
